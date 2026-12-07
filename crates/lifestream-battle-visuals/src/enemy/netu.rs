//! Defines NETU and REIKI, a heat column with a ring of rock debris in the arena center.
//!
//! No scene attack selects [`NETU`](crate::enemy::netu::NETU) (enemy effect `0x12`) or
//! [`REIKI`](crate::enemy::netu::REIKI) (enemy effect `0x62`); they are defined for mods. [`Heat`]
//! is a mask-wide owner. Every element sits at fixed native arena coordinates; no actor point
//! places them. NETU adds a red screen overlay, REIKI darkens the arena, plays a sound and adds a
//! blue screen overlay.
//!
//! # Timeline
//!
//! | Age | NETU | REIKI |
//! | --- | --- | --- |
//! | 0 | Starts the column and the ring at native `(0, -1200, 0)`. | Same; plays sound `0x164` at the acting enemy and darkens the arena toward black (stage fade `0x100` per tick to `0x1000`). |
//! | 12 | Starts the red overlay. | Starts the blue overlay. |
//! | 28 | Requests a stage fade to zero, which keeps the unchanged arena. | Brings the arena back: stage fade `-0x100` per tick to zero. |
//! | 35 | Reveals every result. | Same. |
//! | 50 | Returns once the children end. | Same. |
//!
//! # Children
//!
//! Children draw first and then move. A fade control `f` keeps
//! `(255 - (f >> 4)) & 255` of 255 when `f >> 4 < 256` and none otherwise; a
//! plain control `k` below 128 keeps `2 * k`; a sprite gray `g` below 128
//! draws at `2 * g` of 255. Meshes inherit the black tint of the frame, so
//! a control mixes the mesh colors toward black.
//!
//! | Child | Ages | Drawing |
//! | --- | --- | --- |
//! | Column | 0..=29 | `NETU1` at Q12 scale `0x400 * a`, fade control `0x1000 - 0x80 * I`; `UCHI(1 + a % 10)` at the same scale, control `8 * I`; `HIKARI` group 0 facing the camera at Q12 scale `0x2000`, gray `8 * I`. |
//! | Ring | 0..=19 | `WA` at the column point turned by native Euler Y `64 * a`, Q12 scale `2000 * a`, control `128 - 6 * a`; `KAGE` group 0 lying on the floor below it (native Euler X `0x400`), Q12 scale `800 * a`, gray `128 - 6 * a`. |
//! | Shard | 0..=14 | `HAHEN1` group `random & 15` facing the camera at Q12 scale `0x2000`, gray `128 - 8 * a`, unblended. Then rises by native Y 300. |
//! | Rock | 0..=14 | `ISI(1 + random & 3)` rolled about native Z by a random start angle plus `0x100 * a`, Q12 scale `0x1000`, control `128 - 8 * a`, unblended. Then rises by native Y 100. |
//! | Smoke | 0..=7 | `KEMU1` group `a` facing the camera at Q12 scale `0x2000` from the stage page. |
//! | Overlay | 0..=31 | Additive screen color `r` in red (NETU) or blue (REIKI); after the draw `r` rises by 15 on ages 0..=15 and falls by 15 on ages 17..=31. |
//!
//! The column's control `I` starts at 16 and falls by 1 after its draws of
//! ages 15..=29. The column moves the camera focus by native Y `+0x20` on
//! even ages and `-0x20` on odd ages; the change reaches the view on the next
//! tick.
//!
//! After each draw the ring starts children on the floor circle of native
//! radius `240 * a` about the arena center, each at its own random angle:
//! NETU starts two shards, a rock and four smoke puffs; REIKI starts one
//! shard, a rock and four smoke puffs. Every child draws on its birth tick.
//!
//! | Sprite | NETU blending | REIKI blending |
//! | --- | --- | --- |
//! | `KAGE` | Subtractive | Unblended |
//! | `HIKARI`, `KEMU1` | Additive | Additive |
//!
//! NETU's smoke binds stage page `seffect3`, REIKI's binds `seffect1`.
//!
//! # Differences
//!
//! - The REIKI ring writes the position and group of its shard twice and keeps
//!   the second values. Lifestream draws both value pairs and keeps the
//!   second. Random values come from the effect's visual stream in a
//!   different draw order. Category: randomness details.
//! - The children of the cast update in creation order. The original updates
//!   them in callback slot order, which can differ when a slot is reused
//!   (slot order).

use super::frames::continued;
use crate::native::world_float;
use crate::sprite_euler;
use lifestream_battle::authoring::color;
use lifestream_battle::authoring::recipe::{RampTop, StageRamp};
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::{euler_xyz, euler_yxz};
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, QuadSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        ArenaFadeRecipe, ArenaTarget, BasisFrame, CameraRecipe, EffectAnchor, EffectOperation,
        FrameHeading, FrameRecipe, FrameSlot, MeshAnimation, MeshAssetId, MeshMotion, MeshRecipe,
        MeshSample, ParticleDistribution, ParticleRecipe, PointSelection, ScreenOrigin,
        SoundRecipe, SpriteAssetId, SpriteBasis, SpriteChoice, SpriteColor, SpriteOrientation,
        SpritePlayback, SpriteRecipe, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::{borrow::Cow, mem, sync::Arc};

/// Declares the mesh, sprite, overlay assets of NETU and its dispatch entry.
///
/// Mesh descriptors have multiplier 25; `ISI1..4` use flags `0x00b4`
/// (unblended) and the others `0x00b1` (additive). Palette rows are the
/// packed palette `>> 6` minus the palette origin 480.
pub(crate) static NETU: EffectScript = EffectScript {
    name: "netu",
    assets: &[
        mesh(RING.0, "ff7/data/battle/special/netu/wa.rsd"),
        mesh(HEAT.0, "ff7/data/battle/special/netu/netu1.rsd"),
        mesh(COLUMN[0].0, "ff7/data/battle/special/netu/uchi1.rsd"),
        mesh(COLUMN[1].0, "ff7/data/battle/special/netu/uchi2.rsd"),
        mesh(COLUMN[2].0, "ff7/data/battle/special/netu/uchi3.rsd"),
        mesh(COLUMN[3].0, "ff7/data/battle/special/netu/uchi4.rsd"),
        mesh(COLUMN[4].0, "ff7/data/battle/special/netu/uchi5.rsd"),
        mesh(COLUMN[5].0, "ff7/data/battle/special/netu/uchi6.rsd"),
        mesh(COLUMN[6].0, "ff7/data/battle/special/netu/uchi7.rsd"),
        mesh(COLUMN[7].0, "ff7/data/battle/special/netu/uchi8.rsd"),
        mesh(COLUMN[8].0, "ff7/data/battle/special/netu/uchi9.rsd"),
        mesh(COLUMN[9].0, "ff7/data/battle/special/netu/uchi10.rsd"),
        rock(ROCKS[0].0, "ff7/data/battle/special/netu/isi1.rsd"),
        rock(ROCKS[1].0, "ff7/data/battle/special/netu/isi2.rsd"),
        rock(ROCKS[2].0, "ff7/data/battle/special/netu/isi3.rsd"),
        rock(ROCKS[3].0, "ff7/data/battle/special/netu/isi4.rsd"),
        OVERLAY_QUAD,
        // Packed palette 0x7908 selects row 4; request command 0x2c draws unblended.
        bank(
            SHARD.0,
            "ff7/data/battle/special/netu/hahen1.s",
            NETU_PAGE,
            16,
            4,
            EffectBlend::Opaque,
        ),
        // Packed palette 0x79c7 selects row 7 of the stage page; page word 0x3a selects additive blending.
        bank(
            SMOKE.0,
            "ff7/data/battle/special/netu/kemu1.s",
            "ff7/data/battle/seffect3.tex",
            8,
            7,
            EffectBlend::Additive,
        ),
        // Packed palette 0x7948 selects row 5.
        bank(
            LIGHT.0,
            "ff7/data/battle/special/netu/hikari.s",
            NETU_PAGE,
            1,
            5,
            EffectBlend::Additive,
        ),
        // Packed palette 0x78c8 selects row 3; page word 0x4f selects subtractive blending.
        bank(
            SHADOW.0,
            "ff7/data/battle/special/netu/kage.s",
            NETU_PAGE,
            1,
            3,
            EffectBlend::Subtractive,
        ),
    ],
    entries: &EffectScriptEntry::start(&NETU_START),
};

/// Declares the mesh, sprite, overlay assets of REIKI and its dispatch entry.
///
/// Descriptor flags, multipliers and palette rows follow [`NETU`]; `KAGE`
/// draws through request command `0x2c`, which is unblended.
pub(crate) static REIKI: EffectScript = EffectScript {
    name: "reiki",
    assets: &[
        mesh(RING.0, "ff7/data/battle/special/reiki/wa.rsd"),
        mesh(HEAT.0, "ff7/data/battle/special/reiki/netu1.rsd"),
        mesh(COLUMN[0].0, "ff7/data/battle/special/reiki/uchi1.rsd"),
        mesh(COLUMN[1].0, "ff7/data/battle/special/reiki/uchi2.rsd"),
        mesh(COLUMN[2].0, "ff7/data/battle/special/reiki/uchi3.rsd"),
        mesh(COLUMN[3].0, "ff7/data/battle/special/reiki/uchi4.rsd"),
        mesh(COLUMN[4].0, "ff7/data/battle/special/reiki/uchi5.rsd"),
        mesh(COLUMN[5].0, "ff7/data/battle/special/reiki/uchi6.rsd"),
        mesh(COLUMN[6].0, "ff7/data/battle/special/reiki/uchi7.rsd"),
        mesh(COLUMN[7].0, "ff7/data/battle/special/reiki/uchi8.rsd"),
        mesh(COLUMN[8].0, "ff7/data/battle/special/reiki/uchi9.rsd"),
        mesh(COLUMN[9].0, "ff7/data/battle/special/reiki/uchi10.rsd"),
        rock(ROCKS[0].0, "ff7/data/battle/special/reiki/isi1.rsd"),
        rock(ROCKS[1].0, "ff7/data/battle/special/reiki/isi2.rsd"),
        rock(ROCKS[2].0, "ff7/data/battle/special/reiki/isi3.rsd"),
        rock(ROCKS[3].0, "ff7/data/battle/special/reiki/isi4.rsd"),
        OVERLAY_QUAD,
        bank(
            SHARD.0,
            "ff7/data/battle/special/reiki/hahen1.s",
            REIKI_PAGE,
            16,
            4,
            EffectBlend::Opaque,
        ),
        bank(
            SMOKE.0,
            "ff7/data/battle/special/reiki/kemu1.s",
            "ff7/data/battle/seffect1.tex",
            8,
            7,
            EffectBlend::Additive,
        ),
        bank(
            LIGHT.0,
            "ff7/data/battle/special/reiki/hikari.s",
            REIKI_PAGE,
            1,
            5,
            EffectBlend::Additive,
        ),
        bank(
            SHADOW.0,
            "ff7/data/battle/special/reiki/kage.s",
            REIKI_PAGE,
            1,
            3,
            EffectBlend::Opaque,
        ),
    ],
    entries: &EffectScriptEntry::start(&REIKI_START),
};

/// Defines the NETU `NETSU03` texture page.
const NETU_PAGE: &str = "ff7/data/battle/special/netu/netsu03.tex";
/// Defines the REIKI `NETSU03` texture page.
const REIKI_PAGE: &str = "ff7/data/battle/special/reiki/netsu03.tex";

/// Declares the untextured additive quad that covers the 320x240 logical viewport.
const OVERLAY_QUAD: EffectAsset =
    EffectAsset::Quad(QuadSource::viewport(OVERLAY, EffectBlend::Additive));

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

/// Declares sprite bank `asset` from table `table` with `groups` groups under palette row `palette` and blend `blend`.
const fn bank(
    asset: usize,
    table: &'static str,
    texture: &'static str,
    groups: usize,
    palette: u8,
    blend: EffectBlend,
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
            blend,
        )
    })
}

/// Identifies the `WA` ring mesh.
const RING: MeshAssetId = MeshAssetId(0);
/// Identifies the `NETU1` column mesh.
const HEAT: MeshAssetId = MeshAssetId(1);
/// Identifies the `UCHI1..10` column meshes.
const COLUMN: [MeshAssetId; 10] = [
    MeshAssetId(2),
    MeshAssetId(3),
    MeshAssetId(4),
    MeshAssetId(5),
    MeshAssetId(6),
    MeshAssetId(7),
    MeshAssetId(8),
    MeshAssetId(9),
    MeshAssetId(10),
    MeshAssetId(11),
];
/// Identifies the `ISI1..4` rock meshes.
const ROCKS: [MeshAssetId; 4] = [
    MeshAssetId(12),
    MeshAssetId(13),
    MeshAssetId(14),
    MeshAssetId(15),
];
/// Identifies the overlay quad.
const OVERLAY: MeshAssetId = MeshAssetId(16);
/// Identifies the `HAHEN1` shard bank.
const SHARD: SpriteAssetId = SpriteAssetId(0);
/// Identifies the `KEMU1` smoke bank.
const SMOKE: SpriteAssetId = SpriteAssetId(1);
/// Identifies the `HIKARI` column light bank.
const LIGHT: SpriteAssetId = SpriteAssetId(2);
/// Identifies the `KAGE` floor shadow bank.
const SHADOW: SpriteAssetId = SpriteAssetId(3);
/// Lists the palette row of each sprite bank.
const PALETTES: [u8; 4] = [4, 7, 5, 3];

/// Identifies the world-axis frame captured on age 0.
const WORLD: usize = 0;
/// Defines the stage fade ramp duration in battle frames.
const FADE_TICKS: u32 = 16;
/// Defines the owner age that starts the overlay.
const OVERLAY_AGE: u32 = 12;
/// Defines the owner age that requests the stage fade to zero.
const FADE_BACK_AGE: u32 = 28;
/// Defines the owner age that reveals every result.
const REVEAL_AGE: u32 = 35;
/// Defines the owner age at which the root may return.
const OWNER_TICKS: u32 = 50;
/// Defines the native column point.
const COLUMN_POINT: IVec3 = IVec3::new(0, -1200, 0);
/// Defines the draws of the column.
const COLUMN_TICKS: i32 = 30;
/// Defines the draws of the ring.
const RING_TICKS: i32 = 20;
/// Defines the draws of a shard and a rock.
const DEBRIS_TICKS: i32 = 15;
/// Defines the draws of a smoke puff, one per `KEMU1` group.
const SMOKE_TICKS: i32 = 8;
/// Defines the draws of the overlay.
const OVERLAY_TICKS: i32 = 32;

/// Continuity keys of the `HEAT` and column meshes.
const COLUMN_KEY: u16 = 0;
/// Continuity key of the `WA` ring.
const RING_KEY: u16 = 2;
/// Continuity key of the `KAGE` shadow below the ring.
const SHADOW_KEY: u16 = 3;
/// Continuity keys of the shards, plus two per ring age at their start and the birth order.
const SHARD_KEY: u16 = 0x100;
/// Continuity keys of the rocks, plus the ring age at their start.
const ROCK_KEY: u16 = 0x200;

/// Plays the owner timeline and every child of the cast.
#[derive(Clone)]
struct Heat {
    /// Reports whether this is REIKI: arena darkening, sound `0x164`, one shard per ring age and a blue overlay.
    reiki: bool,
    /// Column age, or `None` before the column starts.
    column: Option<i32>,
    /// Column control `I`.
    control: i32,
    /// Ring age, or `None` before the ring starts.
    ring: Option<i32>,
    /// Overlay age, or `None` before age 12.
    overlay: Option<i32>,
    /// Overlay intensity word `r`.
    intensity: i32,
    /// Live shards: native point, group, age and continuity key.
    shards: Vec<(IVec3, usize, i32, u16)>,
    /// Live rocks: native point, mesh index `0..=3`, native Z roll word, age and continuity key.
    rocks: Vec<(IVec3, usize, i32, i32, u16)>,
    /// Live smoke puffs: native point and age.
    smoke: Vec<(IVec3, i32)>,
}

/// Supplies the NETU state cloned at each start.
static NETU_START: Heat = Heat {
    reiki: false,
    column: None,
    control: 16,
    ring: None,
    overlay: None,
    intensity: 0,
    shards: Vec::new(),
    rocks: Vec::new(),
    smoke: Vec::new(),
};

/// Supplies the REIKI state cloned at each start.
static REIKI_START: Heat = Heat {
    reiki: true,
    column: None,
    control: 16,
    ring: None,
    overlay: None,
    intensity: 0,
    shards: Vec::new(),
    rocks: Vec::new(),
    smoke: Vec::new(),
};

/// Returns the sprite color of request gray `gray`: below 128 it draws at `2 * gray` of 255, otherwise white.
fn gray(gray: i32) -> Vec4 {
    let value = color::modulation(gray);
    Vec4::new(value, value, value, 1.0)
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

/// Builds a one-tick sprite of `bank` group `group` at native `point` with Q12 scale `scale`.
///
/// `orientation` selects a camera-facing quad or a world sheet.
fn sprite(
    bank: SpriteAssetId,
    group: usize,
    point: IVec3,
    scale: i32,
    color: Vec4,
    orientation: SpriteOrientation,
) -> EffectOperation {
    let palette = PALETTES.get(bank.0).cloned().unwrap_or(0);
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
            color: SpriteColor::Fixed { color },
            orientation,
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

/// Returns a random native point on the floor circle of native `radius` about the arena center.
fn circle(context: &mut EffectContext, radius: i32) -> IVec3 {
    let (sin, cos) = Trig::F32Trunc.sin_cos(Angle(context.random.random_range(0..0x1000)));
    IVec3::new(cos.mul(radius), 0, sin.mul(radius))
}

impl Heat {
    /// Draws the column, the ring and the overlay and starts the ring's children.
    fn assemblies(&mut self, context: &mut EffectContext, operations: &mut Vec<EffectOperation>) {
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
            if let Some(mesh) = COLUMN.get((age % 10) as usize).cloned() {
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
            // The request stores the gray as a byte.
            let light = i32::from((8 * self.control) as u8);
            operations.push(sprite(
                LIGHT,
                0,
                COLUMN_POINT,
                0x2000,
                gray(light),
                SpriteOrientation::Camera,
            ));
            if age > 14 {
                self.control -= 1;
            }
            self.column = Some(age + 1);
        }
        if let Some(age) = self.ring.filter(|age| *age < RING_TICKS) {
            operations.push(continued(
                clip(
                    RING,
                    COLUMN_POINT,
                    euler_yxz(IVec3::new(0, 64 * age, 0)),
                    2000 * age,
                    color::keep(color::modulation(128 - 6 * age)),
                ),
                RING_KEY,
            ));
            // The shadow lies on the floor: native Euler X 0x400 turns the quad plane into the ground plane.
            operations.push(continued(
                sprite(
                    SHADOW,
                    0,
                    IVec3::new(COLUMN_POINT.x, 0, COLUMN_POINT.z),
                    800 * age,
                    gray(128 - 6 * age),
                    SpriteOrientation::Euler {
                        basis: SpriteBasis::Frame(BasisFrame::Anchor),
                        angles: VectorSpread::Fixed {
                            value: sprite_euler(Vec3::new(1024.0, 0.0, 0.0)),
                        },
                        rates: VectorSpread::Fixed { value: Vec3::ZERO },
                    },
                ),
                SHADOW_KEY,
            ));
            let radius = 240 * age;
            let writes = if self.reiki { 1 } else { 2 };
            // The ring starts at most two shards and one rock per age.
            let birth = age as u16;
            for order in 0..writes {
                let mut point = circle(context, radius);
                let mut group = context.random.random_range(0..16);
                if self.reiki {
                    // The REIKI shard keeps the second of two position and group writes.
                    point = circle(context, radius);
                    group = context.random.random_range(0..16);
                }
                self.shards
                    .push((point, group, 0, SHARD_KEY + 2 * birth + order));
            }
            let point = circle(context, radius);
            let variant = context.random.random_range(0..4);
            let roll = context.random.random_range(0..0x1000);
            self.rocks.push((point, variant, roll, 0, ROCK_KEY + birth));
            for _ in 0..4 {
                let point = circle(context, radius);
                self.smoke.push((point, 0));
            }
            self.ring = Some(age + 1);
        }
        if let Some(age) = self.overlay.filter(|age| *age < OVERLAY_TICKS) {
            // The overlay takes the word's low byte into one channel.
            let value = color::flat(i32::from(self.intensity as u8));
            let color = if self.reiki {
                Vec4::new(0.0, 0.0, value, 1.0)
            } else {
                Vec4::new(value, 0.0, 0.0, 1.0)
            };
            operations.push(EffectOperation::Mesh(MeshRecipe {
                mesh: OVERLAY,
                motion: Some(MeshMotion::Screen(ScreenOrigin::CENTER)),
                animation: MeshAnimation::Samples(Arc::new([MeshSample {
                    display_mix: color,
                    ..MeshSample::IDENTITY
                }])),
                ..MeshRecipe::DEFAULT
            }));
            if age < 16 {
                self.intensity += 15;
            }
            if age > 16 {
                self.intensity -= 15;
            }
            self.overlay = Some(age + 1);
        }
    }

    /// Draws and moves the shards, the rocks and the smoke.
    fn debris(&mut self, operations: &mut Vec<EffectOperation>) {
        let shards = mem::take(&mut self.shards);
        for (point, group, age, key) in &shards {
            operations.push(continued(
                sprite(
                    SHARD,
                    *group,
                    *point,
                    0x2000,
                    gray(128 - 8 * *age),
                    SpriteOrientation::Camera,
                ),
                *key,
            ));
        }
        self.shards = shards
            .into_iter()
            .map(|(point, group, age, key)| (point - IVec3::new(0, 300, 0), group, age + 1, key))
            .filter(|(_, _, age, _)| *age < DEBRIS_TICKS)
            .collect();
        for (point, variant, roll, age, key) in &mut self.rocks {
            if let Some(mesh) = ROCKS.get(*variant).cloned() {
                operations.push(continued(
                    clip(
                        mesh,
                        *point,
                        euler_xyz(IVec3::new(0, 0, *roll)),
                        0x1000,
                        color::keep(color::modulation(128 - 8 * *age)),
                    ),
                    *key,
                ));
            }
            point.y -= 100;
            *roll += 0x100;
            *age += 1;
        }
        self.rocks.retain(|(.., age, _)| *age < DEBRIS_TICKS);
        let smoke = mem::take(&mut self.smoke);
        for (point, age) in &smoke {
            operations.push(sprite(
                SMOKE,
                *age as usize,
                *point,
                0x2000,
                gray(128),
                SpriteOrientation::Camera,
            ));
        }
        self.smoke = smoke
            .into_iter()
            .map(|(point, age)| (point, age + 1))
            .filter(|(_, age)| *age < SMOKE_TICKS)
            .collect();
    }

    /// Reports whether every child has ended.
    fn idle(&self) -> bool {
        self.shards.is_empty() && self.rocks.is_empty() && self.smoke.is_empty()
    }
}

impl EffectBehavior for Heat {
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
            if self.reiki {
                operations.push(EffectOperation::ArenaFade {
                    recipe: ArenaFadeRecipe {
                        samples: Cow::Owned(
                            StageRamp::q16(
                                0x1000,
                                FADE_TICKS,
                                FADE_BACK_AGE,
                                FADE_TICKS,
                                RampTop::Peak,
                            )
                            .weights(FADE_BACK_AGE + FADE_TICKS + 1),
                        ),
                        color: Vec3::ZERO,
                    },
                    target: ArenaTarget::Mix,
                });
                operations.push(EffectOperation::sound(SoundRecipe::at(
                    0x164,
                    EffectAnchor::source(PointSelection::Attachment(0)),
                )));
            }
            self.column = Some(0);
            self.ring = Some(0);
        }
        // The focus offset of column age a reaches the view on tick a + 1.
        if age == 1 {
            operations.push(EffectOperation::Camera(CameraRecipe::focus_alternating(
                COLUMN_TICKS as u16,
                -0.32,
            )));
        }
        if age == OVERLAY_AGE {
            self.overlay = Some(0);
        }
        self.assemblies(context, &mut operations);
        self.debris(&mut operations);
        let mut root = context.branch(None, 0);
        root.start_all(operations)?;
        if age == REVEAL_AGE {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age + 1 >= OWNER_TICKS && self.idle()))
    }
}
