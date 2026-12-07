//! Defines S_BLESS and SAIKYO, a heat column with a ring of rock debris in the arena center.
//!
//! Blue Dragon Breath and the Right and Left Breath 2 attacks play
//! [`S_BLESS`](crate::enemy::s_bless::S_BLESS) (enemy effect `0x6a`); Dark Dragon Breath and Deen
//! play [`SAIKYO`](crate::enemy::s_bless::SAIKYO) (enemy effect `0x75`). [`Breath`] is a mask-wide
//! owner. Every element sits at fixed native arena coordinates; no actor point places them. S_BLESS
//! adds ground domes with sparks before the column and starts electric sparks from the column;
//! SAIKYO starts sound waves from the column and adds a red screen overlay.
//!
//! # Timeline
//!
//! Ages are owner ages. `C` is the column age: 20 for S_BLESS, 0 for SAIKYO.
//!
//! | Age | S_BLESS | SAIKYO |
//! | --- | --- | --- |
//! | 0 | Darkens the arena toward black (stage fade `0x100` per tick to `0x1000`); plays sound `0x173`. | Darkens the arena as S_BLESS does. |
//! | 0..=7 | Starts a ground dome and an early spark at a random native point `(random % 6000 - 3000, 0, random % 6000 - 3000)`. | |
//! | `C` | Starts the column and the ring at native `(0, -1200, 0)`; plays sound `0x164`. | Same. |
//! | 12 | | Starts the overlay. |
//! | 48 / 28 | Brings the arena back: stage fade `-0x100` per tick to zero. | Same. |
//! | 60 / 40 | Reveals every result. | Same. |
//! | 70 / 50 | Returns once the children end. | Same. |
//!
//! # Children
//!
//! Children draw first and then move. A fade control `f` keeps
//! `(255 - (f >> 4)) & 255` of 255 when `f >> 4 < 256` and none otherwise; a
//! plain control `k` below 128 keeps `2 * k`; a sprite gray `g` below 128
//! draws at `2 * g` of 255.
//!
//! | Child | Ages | Drawing |
//! | --- | --- | --- |
//! | Ground dome | 0..=27 | `DOMU` and `DOSOTO` turned by native Euler Y `64 * a`, Q12 scale `600 * a`, control `16 * i` with `i = 8` before age 20 and `28 - a` after; `HIKARI2` group 0 at Q12 scale `0x1000` (even) or `0x1400` (odd). |
//! | Early spark | 0..=27 | `ELEC1` or `ELEC2` at Q12 scale `0x2000`, groups `0..=13`, then `2..=15`. |
//! | Column | 0..=29 | `NETU1` at Q12 scale `0x400 * a`, fade control `0x1000 - 0x80 * I`; `UCHI(1 + (a & 7))` at the same scale, control `8 * I`; `HIKARI1` group 0 at Q12 scale `0x2000`, gray `8 * I`. |
//! | Late spark | 0..=13 | `ELEC3` or `ELEC4` at the column point, rolled by its birth angle, Q12 scale `0x3000`, group `a`. |
//! | Wave | 0..=11 | A random `ONPA1..7` group 0 rolled by `0x100 * a` at Q12 scale `0x1400`, gray `16 * i` with `i = 8` through age 4 and `12 - a` after. Then moves by its velocity. |
//! | Ring | 0..=19 | `WA` at the column point and `KAGE` on the floor below it, both turned by native Euler Y `64 * a`, Q12 scales `2000 * a` and `800 * a`, fade control `128 - 6 * a`. |
//! | Shard | 0..=14 | `HAHEN1` group `random % 7` at Q12 scale `0x2000`, gray `128 - 8 * a`. Then rises by native Y 300. |
//! | Rock | 0..=14 | `IWA(1 + random % 4)` rolled about native Z by a random start angle plus `0x100 * a`, Q12 scale `0x1000`, control `128 - 8 * a`. Then rises by native Y 400. |
//! | Smoke | 0..=15 | `KEMU1` group `a` at Q12 scale `0x3000`. |
//! | Overlay | 0..=31 | Additive screen RGB `(r, r >> 2, 0)`; after the draw `r` rises by 15 on ages 0..=15 and falls by 15 on ages 17..=31. |
//!
//! The column's control `I` starts at 16 and falls by 1 after its draws of
//! ages 15..=29. The column moves the camera focus by native Y `+0x20` on
//! even ages and `-0x20` on odd ages; the change reaches the view on the next
//! tick. On its ages 0..=11 the S_BLESS column starts a late spark with roll
//! `s * 340 - 100 + random % 200` for sector `s` of the order
//! `[2, 8, 5, 0, 3, 10, 1, 4, 6, 11, 7, 9]`; the SAIKYO column starts four
//! waves with native velocity `(0, 400, 0)` turned about Z, then X, by
//! random angles.
//!
//! After each draw the ring starts children on the floor circle of native
//! radius `240 * a` about the arena center, each at its own random angle: a
//! shard, a rock on even ages and three smoke puffs.
//!
//! Sparks and waves belong to the actor pool and draw from the tick after
//! their birth. Every sprite draws additively and faces the camera.
//!
//! # Differences
//!
//! - The original never resets the S_BLESS column control, so a cast after
//!   another starts at 1 instead of 16 and can drive the control negative.
//!   Lifestream starts every cast at 16 (shared-state side effect between
//!   casts).
//! - The SAIKYO ring selects shard groups `random % 16` of a seven-group
//!   table, so groups 7..=15 read data past the table. Lifestream draws
//!   `random % 7` (memory read past the table).
//! - Random values come from the effect's visual stream in a different draw
//!   order; the original draws a first shard position and group that the
//!   second draw replaces. Category: randomness details.
//! - The children of the cast update in creation order. The original updates
//!   them in callback slot order, which can differ when a slot is reused
//!   (slot order).

use super::frames::continued;
use crate::native::world_float;
use lifestream_battle::authoring::color;
use lifestream_battle::authoring::recipe::{RampTop, StageRamp};
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::{euler_xyz, euler_yxz};
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, QuadSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        ArenaFadeRecipe, ArenaTarget, CameraRecipe, EffectAnchor, EffectOperation, FrameHeading,
        FrameRecipe, FrameSlot, MeshAnimation, MeshAssetId, MeshMotion, MeshRecipe, MeshSample,
        ParticleDistribution, ParticleRecipe, ScreenOrigin, SoundRecipe, SpriteAngle,
        SpriteAssetId, SpriteChoice, SpriteColor, SpritePlayback, SpriteRecipe, SpriteRotation,
        SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::{borrow::Cow, mem, sync::Arc};

const START_SOUND: u16 = 0x173;
const COLUMN_SOUND: u16 = 0x164;

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F32Trunc;

/// Declares the meshes, the sprite banks and the dispatch entry of the S_BLESS breaths.
///
/// Mesh descriptors have multiplier 25; `IWA1..4` use flags `0x00b4`
/// (unblended) and the others `0x00b1` (additive). Sprite descriptors have
/// flags `0x2a39` (additive); palette rows are the packed palette `>> 6`
/// minus 480. `ELEC3` and `ELEC4` load from the battle directory.
pub(crate) static S_BLESS: EffectScript = EffectScript {
    name: "s_bless",
    assets: &[
        mesh(RING.0, "ff7/data/battle/special/s_bless/wa.rsd"),
        mesh(SHADOW.0, "ff7/data/battle/special/s_bless/kage.rsd"),
        mesh(HEAT.0, "ff7/data/battle/special/s_bless/netu1.rsd"),
        mesh(COLUMN[0].0, "ff7/data/battle/special/s_bless/uchi1.rsd"),
        mesh(COLUMN[1].0, "ff7/data/battle/special/s_bless/uchi2.rsd"),
        mesh(COLUMN[2].0, "ff7/data/battle/special/s_bless/uchi3.rsd"),
        mesh(COLUMN[3].0, "ff7/data/battle/special/s_bless/uchi4.rsd"),
        mesh(COLUMN[4].0, "ff7/data/battle/special/s_bless/uchi5.rsd"),
        mesh(COLUMN[5].0, "ff7/data/battle/special/s_bless/uchi6.rsd"),
        mesh(COLUMN[6].0, "ff7/data/battle/special/s_bless/uchi7.rsd"),
        mesh(COLUMN[7].0, "ff7/data/battle/special/s_bless/uchi8.rsd"),
        rock(ROCKS[0].0, "ff7/data/battle/special/s_bless/iwa1.rsd"),
        rock(ROCKS[1].0, "ff7/data/battle/special/s_bless/iwa2.rsd"),
        rock(ROCKS[2].0, "ff7/data/battle/special/s_bless/iwa3.rsd"),
        rock(ROCKS[3].0, "ff7/data/battle/special/s_bless/iwa4.rsd"),
        mesh(DOME.0, "ff7/data/battle/special/s_bless/domu.rsd"),
        mesh(DOME_OUTER.0, "ff7/data/battle/special/s_bless/dosoto.rsd"),
        // Packed palette 0x7908 selects row 4.
        bank(
            SHARD.0,
            "ff7/data/battle/special/s_bless/hahen1.s",
            S_BLESS_03,
            7,
            4,
        ),
        // Packed palette 0x7a48 selects row 9.
        bank(
            SMOKE.0,
            "ff7/data/battle/special/s_bless/kemu1.s",
            S_BLESS_03,
            16,
            9,
        ),
        // Packed palette 0x7948 selects row 5.
        bank(
            COLUMN_LIGHT.0,
            "ff7/data/battle/special/s_bless/hikari1.s",
            S_BLESS_03,
            1,
            5,
        ),
        // Packed palette 0x7a88 selects row 10.
        bank(
            DOME_LIGHT.0,
            "ff7/data/battle/special/s_bless/hikari2.s",
            S_BLESS_02,
            1,
            10,
        ),
        // Packed palette 0x7888 selects row 2.
        bank(
            SPARKS[0].0,
            "ff7/data/battle/special/s_bless/elec1.s",
            S_BLESS_02,
            16,
            2,
        ),
        bank(
            SPARKS[1].0,
            "ff7/data/battle/special/s_bless/elec2.s",
            S_BLESS_02,
            16,
            2,
        ),
        // Packed palette 0x7848 selects row 1.
        bank(SPARKS[2].0, "ff7/data/battle/elec3.s", S_BLESS_02, 14, 1),
        bank(SPARKS[3].0, "ff7/data/battle/elec4.s", S_BLESS_02, 14, 1),
    ],
    entries: &EffectScriptEntry::start(&BLUE_BREATH),
};

/// Declares the meshes, the sprite banks, the overlay quad and the dispatch entry of the SAIKYO breaths.
///
/// Descriptor flags, multipliers and palette rows follow [`S_BLESS`].
pub(crate) static SAIKYO: EffectScript = EffectScript {
    name: "saikyo",
    assets: &[
        mesh(RING.0, "ff7/data/battle/special/saikyo/wa.rsd"),
        mesh(SHADOW.0, "ff7/data/battle/special/saikyo/kage.rsd"),
        mesh(HEAT.0, "ff7/data/battle/special/saikyo/netu1.rsd"),
        mesh(COLUMN[0].0, "ff7/data/battle/special/saikyo/uchi1.rsd"),
        mesh(COLUMN[1].0, "ff7/data/battle/special/saikyo/uchi2.rsd"),
        mesh(COLUMN[2].0, "ff7/data/battle/special/saikyo/uchi3.rsd"),
        mesh(COLUMN[3].0, "ff7/data/battle/special/saikyo/uchi4.rsd"),
        mesh(COLUMN[4].0, "ff7/data/battle/special/saikyo/uchi5.rsd"),
        mesh(COLUMN[5].0, "ff7/data/battle/special/saikyo/uchi6.rsd"),
        mesh(COLUMN[6].0, "ff7/data/battle/special/saikyo/uchi7.rsd"),
        mesh(COLUMN[7].0, "ff7/data/battle/special/saikyo/uchi8.rsd"),
        rock(ROCKS[0].0, "ff7/data/battle/special/saikyo/iwa1.rsd"),
        rock(ROCKS[1].0, "ff7/data/battle/special/saikyo/iwa2.rsd"),
        rock(ROCKS[2].0, "ff7/data/battle/special/saikyo/iwa3.rsd"),
        rock(ROCKS[3].0, "ff7/data/battle/special/saikyo/iwa4.rsd"),
        EffectAsset::Quad(QuadSource::viewport(OVERLAY, EffectBlend::Additive)),
        bank(
            SHARD.0,
            "ff7/data/battle/special/saikyo/hahen1.s",
            SAIKYO_03,
            7,
            4,
        ),
        bank(
            SMOKE.0,
            "ff7/data/battle/special/saikyo/kemu1.s",
            SAIKYO_03,
            16,
            9,
        ),
        bank(
            COLUMN_LIGHT.0,
            "ff7/data/battle/special/saikyo/hikari1.s",
            SAIKYO_03,
            1,
            5,
        ),
        // ONPA1..7 use packed palette 0x7848, row 1.
        bank(
            WAVES[0].0,
            "ff7/data/battle/special/saikyo/onpa1.s",
            SAIKYO_02,
            1,
            1,
        ),
        bank(
            WAVES[1].0,
            "ff7/data/battle/special/saikyo/onpa2.s",
            SAIKYO_02,
            1,
            1,
        ),
        bank(
            WAVES[2].0,
            "ff7/data/battle/special/saikyo/onpa3.s",
            SAIKYO_02,
            1,
            1,
        ),
        bank(
            WAVES[3].0,
            "ff7/data/battle/special/saikyo/onpa4.s",
            SAIKYO_02,
            1,
            1,
        ),
        bank(
            WAVES[4].0,
            "ff7/data/battle/special/saikyo/onpa5.s",
            SAIKYO_02,
            1,
            1,
        ),
        bank(
            WAVES[5].0,
            "ff7/data/battle/special/saikyo/onpa6.s",
            SAIKYO_02,
            1,
            1,
        ),
        bank(
            WAVES[6].0,
            "ff7/data/battle/special/saikyo/onpa7.s",
            SAIKYO_02,
            1,
            1,
        ),
    ],
    entries: &EffectScriptEntry::start(&DARK_BREATH),
};

/// Defines the S_BLESS `BREATH02` texture page.
const S_BLESS_02: &str = "ff7/data/battle/special/s_bless/breath02.tex";
/// Defines the S_BLESS `BREATH03` texture page.
const S_BLESS_03: &str = "ff7/data/battle/special/s_bless/breath03.tex";
/// Defines the SAIKYO `BREATH02` texture page.
const SAIKYO_02: &str = "ff7/data/battle/special/saikyo/breath02.tex";
/// Defines the SAIKYO `BREATH03` texture page.
const SAIKYO_03: &str = "ff7/data/battle/special/saikyo/breath03.tex";

/// Declares an additive mesh with the descriptor multiplier 25.
const fn mesh(asset: usize, descriptor: &'static str) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale: 25.0,
        ..MeshSource::new(asset, descriptor, MeshBlend::Fixed(EffectBlend::Additive))
    })
}

/// Declares an unblended rock mesh with the descriptor multiplier 25.
const fn rock(asset: usize, descriptor: &'static str) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale: 25.0,
        // The descriptor draws the mesh opaque.
        ..MeshSource::new(asset, descriptor, MeshBlend::Fixed(EffectBlend::Opaque))
    })
}

/// Declares additive sprite bank `asset` from table `table` with `groups` groups under palette row `palette`.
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

/// Identifies the `WA` ring mesh.
const RING: MeshAssetId = MeshAssetId(0);
/// Identifies the `KAGE` floor ring mesh.
const SHADOW: MeshAssetId = MeshAssetId(1);
/// Identifies the `NETU1` column mesh.
const HEAT: MeshAssetId = MeshAssetId(2);
/// Identifies the `UCHI1..8` column meshes.
const COLUMN: [MeshAssetId; 8] = [
    MeshAssetId(3),
    MeshAssetId(4),
    MeshAssetId(5),
    MeshAssetId(6),
    MeshAssetId(7),
    MeshAssetId(8),
    MeshAssetId(9),
    MeshAssetId(10),
];
/// Identifies the `IWA1..4` rock meshes.
const ROCKS: [MeshAssetId; 4] = [
    MeshAssetId(11),
    MeshAssetId(12),
    MeshAssetId(13),
    MeshAssetId(14),
];
/// Identifies the S_BLESS `DOMU` dome mesh.
const DOME: MeshAssetId = MeshAssetId(15);
/// Identifies the S_BLESS `DOSOTO` dome mesh.
const DOME_OUTER: MeshAssetId = MeshAssetId(16);
/// Identifies the SAIKYO overlay quad.
const OVERLAY: MeshAssetId = MeshAssetId(15);
/// Identifies the `HAHEN1` shard bank.
const SHARD: SpriteAssetId = SpriteAssetId(0);
/// Identifies the `KEMU1` smoke bank.
const SMOKE: SpriteAssetId = SpriteAssetId(1);
/// Identifies the `HIKARI1` column light bank.
const COLUMN_LIGHT: SpriteAssetId = SpriteAssetId(2);
/// Identifies the S_BLESS `HIKARI2` dome light bank.
const DOME_LIGHT: SpriteAssetId = SpriteAssetId(3);
/// Identifies the S_BLESS `ELEC1..4` spark banks.
const SPARKS: [SpriteAssetId; 4] = [
    SpriteAssetId(4),
    SpriteAssetId(5),
    SpriteAssetId(6),
    SpriteAssetId(7),
];
/// Identifies the SAIKYO `ONPA1..7` wave banks.
const WAVES: [SpriteAssetId; 7] = [
    SpriteAssetId(3),
    SpriteAssetId(4),
    SpriteAssetId(5),
    SpriteAssetId(6),
    SpriteAssetId(7),
    SpriteAssetId(8),
    SpriteAssetId(9),
];

/// Identifies the world-axis frame captured on age 0.
const WORLD: usize = 0;
/// Defines the stage fade ramp duration in battle frames.
const FADE_TICKS: u32 = 16;
/// Defines the native column point.
const COLUMN_POINT: IVec3 = IVec3::new(0, -1200, 0);
/// Defines the draws of a ground dome and an early spark.
const DOME_TICKS: i32 = 28;
/// Defines the draws of the column.
const COLUMN_TICKS: i32 = 30;
/// Defines the draws of the ring.
const RING_TICKS: i32 = 20;
/// Defines the draws of a shard and a rock.
const DEBRIS_TICKS: i32 = 15;
/// Defines the draws of a smoke puff, one per `KEMU1` group.
const SMOKE_TICKS: i32 = 16;

/// Continuity keys of the `HEAT` and column meshes.
const COLUMN_KEY: u16 = 0;
/// Continuity keys of the `RING` and `SHADOW` meshes.
const RING_KEY: u16 = 2;
/// First continuity key of the children: domes, waves, shards and rocks.
const CHILD_KEY: u16 = 4;
/// Defines the draws of the overlay.
const OVERLAY_TICKS: i32 = 32;
/// Lists the early spark groups per age.
const EARLY_SPARK_GROUPS: [usize; 28] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15,
];
/// Lists the late spark sectors in birth order.
const SECTORS: [i32; 12] = [2, 8, 5, 0, 3, 10, 1, 4, 6, 11, 7, 9];

/// Plays the owner timeline and every child of the cast.
#[derive(Clone)]
struct Breath {
    /// Reports whether this is S_BLESS: ground domes, electric sparks and sound `0x173`; SAIKYO otherwise.
    blue: bool,
    /// Owner age that starts the column and the ring.
    column_age: u32,
    /// Owner age that starts the arena fade back.
    fade_back_age: u32,
    /// Owner age that reveals every result.
    reveal_age: u32,
    /// Owner age at which the root may return.
    owner_ticks: u32,
    /// Palette row of each sprite bank.
    palettes: &'static [u8],
    /// Live ground domes: native point, age and first of three continuity keys.
    domes: Vec<(IVec3, i32, u16)>,
    /// Live sparks and waves.
    sparks: Vec<Spark>,
    /// Column age, or `None` before the column starts.
    column: Option<i32>,
    /// Column control `I`.
    control: i32,
    /// Ring age, or `None` before the ring starts.
    ring: Option<i32>,
    /// Overlay age, or `None` before age 12 and for S_BLESS.
    overlay: Option<i32>,
    /// Overlay red word `r`.
    red: i32,
    /// Live shards: native point, group, age and continuity key.
    shards: Vec<(IVec3, usize, i32, u16)>,
    /// Live rocks.
    rocks: Vec<Rock>,
    /// Live smoke puffs: native point and age.
    smoke: Vec<(IVec3, i32)>,
    /// First continuity key that no started child uses.
    keys: u16,
}

/// Supplies the S_BLESS state cloned at each start.
static BLUE_BREATH: Breath = Breath {
    blue: true,
    column_age: 20,
    fade_back_age: 48,
    reveal_age: 60,
    owner_ticks: 70,
    palettes: &[4, 9, 5, 10, 2, 2, 1, 1],
    domes: Vec::new(),
    sparks: Vec::new(),
    column: None,
    control: 16,
    ring: None,
    overlay: None,
    red: 0,
    shards: Vec::new(),
    rocks: Vec::new(),
    smoke: Vec::new(),
    keys: CHILD_KEY,
};

/// Supplies the SAIKYO state cloned at each start.
static DARK_BREATH: Breath = Breath {
    blue: false,
    column_age: 0,
    fade_back_age: 28,
    reveal_age: 40,
    owner_ticks: 50,
    palettes: &[4, 9, 5, 1, 1, 1, 1, 1, 1, 1],
    domes: Vec::new(),
    sparks: Vec::new(),
    column: None,
    control: 16,
    ring: None,
    overlay: None,
    red: 0,
    shards: Vec::new(),
    rocks: Vec::new(),
    smoke: Vec::new(),
    keys: CHILD_KEY,
};

/// Selects the drawing rules of a spark.
#[derive(Clone, Copy)]
enum SparkKind {
    /// S_BLESS spark beside a ground dome: `ELEC1` or `ELEC2` groups from [`EARLY_SPARK_GROUPS`].
    Early,
    /// S_BLESS spark from the column: `ELEC3` or `ELEC4` group `age` at a fixed roll.
    Late,
    /// SAIKYO wave from the column: a rolling, fading, moving `ONPA` group 0.
    Wave,
}

/// Stores a spark or wave of the actor pool.
#[derive(Clone)]
struct Spark {
    /// Drawing rules.
    kind: SparkKind,
    /// Native position.
    position: IVec3,
    /// Native velocity per tick.
    velocity: IVec3,
    /// Sprite bank.
    bank: SpriteAssetId,
    /// Native view roll at birth, `0x1000` per turn.
    roll: i32,
    /// Spark age; negative on the birth tick, which does not draw.
    age: i32,
    /// Continuity key of a moving wave; sparks have none.
    key: Option<u16>,
}

impl Spark {
    /// Returns the number of draws.
    fn ticks(&self) -> i32 {
        match self.kind {
            SparkKind::Early => DOME_TICKS,
            SparkKind::Late => 14,
            SparkKind::Wave => 12,
        }
    }
}

/// Stores an `IWA` rock.
#[derive(Clone)]
struct Rock {
    /// Native position.
    position: IVec3,
    /// Rock mesh index `0..=3`.
    variant: usize,
    /// Native Z roll word, `0x1000` per turn.
    roll: i32,
    /// Rock age.
    age: i32,
    /// Continuity key of the rock mesh.
    key: u16,
}

/// Builds a one-tick mesh clip at native `point` with rotation, uniform Q12 scale and display mix.
fn clip(mesh: MeshAssetId, point: IVec3, rotation: Quat, scale: i32, mix: Vec4) -> EffectOperation {
    EffectOperation::Mesh(MeshRecipe {
        anchor: EffectAnchor::frame(WORLD, world_float(point)).unshifted(),
        mesh,
        animation: MeshAnimation::Samples(Arc::new([MeshSample {
            transform: Transform {
                rotation,
                scale: Vec3::splat(Q12(scale).to_f32()),
                ..Transform::IDENTITY
            },
            display_mix: mix,
            ..MeshSample::IDENTITY
        }])),
        ..MeshRecipe::DEFAULT
    })
}

/// Returns a random native point on the floor circle of native `radius` about the arena center.
fn circle(context: &mut EffectContext, radius: i32) -> IVec3 {
    let (sin, cos) = TRIG.sin_cos(Angle(context.random.random_range(0..0x1000)));
    IVec3::new(cos.mul(radius), 0, sin.mul(radius))
}

/// Samples a wave's native velocity: `(0, 400, 0)` turned about native Z, then X.
fn wave_velocity(context: &mut EffectContext) -> IVec3 {
    let (sin_x, cos_x) = TRIG.sin_cos(Angle(context.random.random_range(0..0x1000)));
    let (sin_z, cos_z) = TRIG.sin_cos(Angle(context.random.random_range(0..0x1000)));
    // Rz maps (0, 400, 0) to (-sin_z * 400, cos_z * 400, 0); Rx then turns Y into Z.
    let y = cos_z.mul(400);
    IVec3::new((-sin_z).mul(400), cos_x.mul(y), sin_x.mul(y))
}

impl Breath {
    /// Builds a one-tick camera-facing sprite of `bank` group `group` at native `point` with opaque gray `gray`.
    fn sprite(
        &self,
        bank: SpriteAssetId,
        group: usize,
        point: IVec3,
        scale: i32,
        roll: i32,
        gray: f32,
    ) -> EffectOperation {
        let palette = self.palettes.get(bank.0).cloned().unwrap_or(0);
        EffectOperation::ParticleBurst(ParticleRecipe {
            sprite: SpriteRecipe {
                anchor: EffectAnchor::frame(WORLD, world_float(point)).unshifted(),
                assets: SpriteChoice::Fixed(bank),
                palettes: SpriteChoice::Fixed(palette),
                playback: SpritePlayback::Hold {
                    frame: SpriteChoice::Fixed(group),
                    ticks: 1,
                },
                scale: SpriteScale::uniform(Q12(scale).to_f32()),
                // Native view roll turns the other way in Bevy view axes, where Y points up.
                rotation: SpriteRotation {
                    phase: SpriteAngle::Fixed {
                        angle: -Angle(roll).radians(),
                    },
                    speed: 0.0,
                },
                color: SpriteColor::gray(gray),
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

    /// Draws the domes, the column, the ring and the overlay and starts their children.
    fn assemblies(&mut self, context: &mut EffectContext, operations: &mut Vec<EffectOperation>) {
        let mut domes = mem::take(&mut self.domes);
        for (point, age, key) in &mut domes {
            let rotation = euler_yxz(IVec3::new(0, 64 * *age, 0));
            let intensity = if *age < 20 { 8 } else { 28 - *age };
            let mix = color::keep(color::modulation(16 * intensity));
            operations.push(continued(
                clip(DOME, *point, rotation, 600 * *age, mix),
                *key,
            ));
            operations.push(continued(
                clip(DOME_OUTER, *point, rotation, 600 * *age, mix),
                key.wrapping_add(1),
            ));
            let scale = 0x1000 + 0x400 * (*age & 1);
            operations.push(continued(
                self.sprite(DOME_LIGHT, 0, *point, scale, 0, color::modulation(128)),
                key.wrapping_add(2),
            ));
            *age += 1;
        }
        domes.retain(|(_, age, _)| *age < DOME_TICKS);
        self.domes = domes;
        if let Some(age) = self.column.filter(|age| *age < COLUMN_TICKS) {
            let scale = 0x400 * age;
            operations.push(continued(
                clip(
                    HEAT,
                    COLUMN_POINT,
                    Quat::IDENTITY,
                    scale,
                    color::control_mix(0x1000 - 0x80 * self.control),
                ),
                COLUMN_KEY,
            ));
            if let Some(mesh) = COLUMN.get((age & 7) as usize).cloned() {
                operations.push(continued(
                    clip(
                        mesh,
                        COLUMN_POINT,
                        Quat::IDENTITY,
                        scale,
                        color::keep(color::modulation(8 * self.control)),
                    ),
                    COLUMN_KEY + 1,
                ));
            }
            // The request stores the gray as a byte: 8 * I wraps below zero.
            let light = i32::from((8 * self.control) as u8);
            operations.push(self.sprite(
                COLUMN_LIGHT,
                0,
                COLUMN_POINT,
                0x2000,
                0,
                color::modulation(light),
            ));
            if age < 12 {
                if self.blue {
                    let sector = SECTORS.get(age as usize).cloned().unwrap_or(0);
                    let roll = sector * 340 - 100 + context.random.random_range(0..200);
                    let bank = context.random.random_range(2..4);
                    self.sparks.push(Spark {
                        kind: SparkKind::Late,
                        position: COLUMN_POINT,
                        velocity: IVec3::ZERO,
                        bank: SPARKS.get(bank).cloned().unwrap_or(SpriteAssetId(6)),
                        roll,
                        age: -1,
                        key: None,
                    });
                } else {
                    for _ in 0..4 {
                        let bank = context.random.random_range(0..WAVES.len());
                        let velocity = wave_velocity(context);
                        let key = self.keys;
                        self.keys = self.keys.wrapping_add(1);
                        self.sparks.push(Spark {
                            kind: SparkKind::Wave,
                            position: COLUMN_POINT,
                            velocity,
                            bank: WAVES.get(bank).cloned().unwrap_or(SpriteAssetId(3)),
                            roll: 0,
                            age: -1,
                            key: Some(key),
                        });
                    }
                }
            }
            if age > 14 {
                self.control -= 1;
            }
            self.column = Some(age + 1);
        }
        if let Some(age) = self.ring.filter(|age| *age < RING_TICKS) {
            let rotation = euler_xyz(IVec3::new(0, 64 * age, 0));
            let mix = color::control_mix(128 - 6 * age);
            operations.push(continued(
                clip(RING, COLUMN_POINT, rotation, 2000 * age, mix),
                RING_KEY,
            ));
            operations.push(continued(
                clip(
                    SHADOW,
                    IVec3::new(COLUMN_POINT.x, 0, COLUMN_POINT.z),
                    rotation,
                    800 * age,
                    mix,
                ),
                RING_KEY + 1,
            ));
            let radius = 240 * age;
            let point = circle(context, radius);
            let group = context.random.random_range(0..7);
            let key = self.keys;
            self.keys = self.keys.wrapping_add(2);
            self.shards.push((point, group, 0, key));
            if age % 2 == 0 {
                let position = circle(context, radius);
                let variant = context.random.random_range(0..4);
                let roll = context.random.random_range(0..0x1000);
                self.rocks.push(Rock {
                    position,
                    variant,
                    roll,
                    age: 0,
                    key: key.wrapping_add(1),
                });
            }
            for _ in 0..3 {
                let point = circle(context, radius);
                self.smoke.push((point, 0));
            }
            self.ring = Some(age + 1);
        }
        if let Some(age) = self.overlay.filter(|age| *age < OVERLAY_TICKS) {
            // Red takes the word's low byte; green takes the word shifted right by two.
            let red = color::flat(i32::from(self.red as u8));
            let green = color::flat(i32::from((self.red >> 2) as u8));
            operations.push(EffectOperation::Mesh(MeshRecipe {
                mesh: OVERLAY,
                motion: Some(MeshMotion::Screen(ScreenOrigin::CENTER)),
                animation: MeshAnimation::Samples(Arc::new([MeshSample {
                    display_mix: Vec4::new(red, green, 0.0, 1.0),
                    ..MeshSample::IDENTITY
                }])),
                ..MeshRecipe::DEFAULT
            }));
            if age < 16 {
                self.red += 15;
            }
            if age > 16 {
                self.red -= 15;
            }
            self.overlay = Some(age + 1);
        }
    }

    /// Draws and moves the sparks, the shards, the rocks and the smoke.
    fn debris(&mut self, operations: &mut Vec<EffectOperation>) {
        let mut sparks = mem::take(&mut self.sparks);
        for spark in &mut sparks {
            if spark.age >= 0 {
                let age = spark.age;
                let (group, roll, scale, color) = match spark.kind {
                    SparkKind::Early => (
                        EARLY_SPARK_GROUPS.get(age as usize).cloned().unwrap_or(0),
                        0,
                        0x2000,
                        color::modulation(128),
                    ),
                    SparkKind::Late => (age as usize, spark.roll, 0x3000, color::modulation(128)),
                    SparkKind::Wave => {
                        let intensity = if age <= 4 { 8 } else { 12 - age };
                        (0, 0x100 * age, 0x1400, color::modulation(16 * intensity))
                    }
                };
                let draw = self.sprite(spark.bank, group, spark.position, scale, roll, color);
                operations.push(match spark.key {
                    Some(key) => continued(draw, key),
                    None => draw,
                });
                spark.position += spark.velocity;
            }
            spark.age += 1;
        }
        sparks.retain(|spark| spark.age < spark.ticks());
        self.sparks = sparks;
        let shards = mem::take(&mut self.shards);
        for (point, group, age, key) in &shards {
            operations.push(continued(
                self.sprite(
                    SHARD,
                    *group,
                    *point,
                    0x2000,
                    0,
                    color::modulation(128 - 8 * *age),
                ),
                *key,
            ));
        }
        self.shards = shards
            .into_iter()
            .map(|(point, group, age, key)| (point - IVec3::new(0, 300, 0), group, age + 1, key))
            .filter(|(_, _, age, _)| *age < DEBRIS_TICKS)
            .collect();
        for rock in &mut self.rocks {
            if let Some(mesh) = ROCKS.get(rock.variant).cloned() {
                operations.push(continued(
                    clip(
                        mesh,
                        rock.position,
                        euler_xyz(IVec3::new(0, 0, rock.roll)),
                        0x1000,
                        color::keep(color::modulation(128 - 8 * rock.age)),
                    ),
                    rock.key,
                ));
            }
            rock.position.y -= 400;
            rock.roll += 0x100;
            rock.age += 1;
        }
        self.rocks.retain(|rock| rock.age < DEBRIS_TICKS);
        let smoke = mem::take(&mut self.smoke);
        for (point, age) in &smoke {
            operations.push(self.sprite(
                SMOKE,
                *age as usize,
                *point,
                0x3000,
                0,
                color::modulation(128),
            ));
        }
        self.smoke = smoke
            .into_iter()
            .map(|(point, age)| (point, age + 1))
            .filter(|(_, age)| *age < SMOKE_TICKS)
            .collect();
    }

    /// Reports whether every child that holds the action has ended.
    ///
    /// The sparks and waves run in the original's actor callback pool, so
    /// they do not hold the action.
    fn idle(&self) -> bool {
        self.domes.is_empty()
            && self.shards.is_empty()
            && self.rocks.is_empty()
            && self.smoke.is_empty()
    }
}

impl EffectBehavior for Breath {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let mut operations = Vec::new();
        if age == 0 {
            operations.push(EffectOperation::CaptureFrame(FrameRecipe {
                slot: FrameSlot(WORLD),
                origin: EffectAnchor::INVOCATION,
                // A zero axis mask places the frame at the world origin; heading +Z keeps world axes.
                axes: Vec3::ZERO,
                heading: FrameHeading::Direction(Vec3::Z),
                offset: Vec3::ZERO,
                reach: None,
                floor: false,
            }));
            operations.push(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(
                        StageRamp::q16(
                            0x1000,
                            FADE_TICKS,
                            self.fade_back_age,
                            FADE_TICKS,
                            RampTop::Peak,
                        )
                        .weights(self.fade_back_age + FADE_TICKS + 1),
                    ),
                    color: Vec3::ZERO,
                },
                target: ArenaTarget::Mix,
            });
            if self.blue {
                operations.push(EffectOperation::sound(SoundRecipe::center(START_SOUND)));
            }
        }
        if self.blue && age < 8 {
            let x = context.random.random_range(0..6000) - 3000;
            let z = context.random.random_range(0..6000) - 3000;
            let bank = context.random.random_range(0..2);
            let point = IVec3::new(x, 0, z);
            // Actor-pool children draw from the tick after their birth.
            self.sparks.push(Spark {
                kind: SparkKind::Early,
                position: point,
                velocity: IVec3::ZERO,
                bank: SPARKS.get(bank).cloned().unwrap_or(SpriteAssetId(4)),
                roll: 0,
                age: -1,
                key: None,
            });
            let key = self.keys;
            self.keys = self.keys.wrapping_add(3);
            self.domes.push((point, 0, key));
        }
        if age == self.column_age {
            self.column = Some(0);
            self.ring = Some(0);
            operations.push(EffectOperation::sound(SoundRecipe::center(COLUMN_SOUND)));
        }
        // The focus offset of column age a reaches the view on tick a + 1.
        if age == self.column_age + 1 {
            operations.push(EffectOperation::Camera(CameraRecipe::focus_alternating(
                COLUMN_TICKS as u16,
                -0.32,
            )));
        }
        if !self.blue && age == 12 {
            self.overlay = Some(0);
        }
        self.assemblies(context, &mut operations);
        self.debris(&mut operations);
        let mut root = context.branch(None, 0);
        root.start_all(operations)?;
        if age == self.reveal_age {
            context.reveal_recipients()?;
        }
        // The root releases the action while only sparks and waves remain.
        Ok(if age + 1 >= self.owner_ticks && self.idle() {
            if self.sparks.is_empty() {
                Flow::Return
            } else {
                Flow::Release
            }
        } else {
            Flow::Running
        })
    }
}
