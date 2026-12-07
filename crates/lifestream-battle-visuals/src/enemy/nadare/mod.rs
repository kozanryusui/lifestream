//! Defines NADARE, an avalanche that sweeps across the arena and buries the recipients under breaking ice.
//!
//! Avalanche plays [`NADARE`](crate::enemy::nadare::NADARE) (enemy effect `0x21`). [`Nadare`] is a
//! mask-wide owner of 100 ticks that simulates every child of the cast. Children draw one-tick
//! clips in world axes.
//!
//! # Timeline
//!
//! Ages are owner ages.
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Sets the direction `d` to -1 when the native Z of the recipients' attachment selector 0 center is below the acting enemy's attachment selector 9 Z, otherwise 1. Starts the snow wall; plays sound `0x18b` at the acting enemy. |
//! | 1..=50 | Moves the camera focus by native Y `+0x40` on even wall ages and `-0x40` on odd wall ages; the change reaches the view on the next tick. |
//! | 40 | Starts an ice field at each recipient's attachment selector 0 point and the cast-wide fracture; plays sound `0x189`. |
//! | 70 | Plays sound `0x18a` (fracture age 30). |
//! | 87..=93 | Starts a `HIT1` spark at each recipient's attachment selector 0 point plus independent native offsets in `[-300, 299]`. |
//! | 90 | Reveals every result. |
//! | 100 | Returns after every child finishes. |
//!
//! # Children
//!
//! Children draw first and then move. Mesh controls follow [`color::modulation`];
//! every sprite has gray 128.
//!
//! | Child | Ages | Drawing |
//! | --- | --- | --- |
//! | Snow wall | 0..=49 | `NADARE1` at native `(0, 0, z)`, turned by `-0x400 * d` about native Y, Q12 axes `(0x2000 + 300 * a, 400 * a, 0x5000)`: unblended on ages 0..=41, additive with control `16 * (50 - a)` after. Then `z` gains `v` and `v` gains `-15 * d`, from `z = -0x2000 * d` and `v = 1000 * d`. |
//! | `BAKU1` burst | 0..=15 | Group `a` at Q12 scale `0x3000`. Then moves by native `(0, -100, 900 * d)`. |
//! | Ice field | 0..=59 | Every triangle of [`data::FACES`] additive at the recipient point, Q12 scale `0x1400`, moved by its displacement and darkened by its gray. |
//! | `JO_A` flake | 0..=7 | Group `a` at Q12 scale `0x2000`. Then moves by native Y 80. |
//! | `HIT1` spark | 0..=11 | Group `a` at Q12 scale `0x1800`. |
//!
//! After each draw of wall ages 0..=14 the wall starts six bursts at native
//! `(random % 0x4000 - 0x2000, 0, z)` before its move.
//!
//! After each draw of field ages 30..=47 a field starts a flake at the
//! recipient's X/Z plus `(sin(t) * 700 >> 12, cos(t) * 700 >> 12)` for a
//! random angle `t`, at absolute native Y `-90 * (a - 30) - 200 + random %
//! 400`.
//!
//! # Fracture
//!
//! The triangles rank by the native Y of their first corner, highest first,
//! lower face index first on ties. Every triangle starts with displacement
//! zero and gray 128. On fracture ages 30..=47 the fracture frees the next two
//! ranks; then on every age from 30 each freed triangle moves by native Y 40
//! and its gray falls by 16 to zero. The fracture updates after the fields
//! draw, starts on owner age 40 and ends on its age 60. A gray `g` keeps
//! `2 * g` of 255.
//!
//! # Differences
//!
//! - The `BAKU1` and `HIT1` tables select palette rows 2 and 3, which the PC
//!   textures lack; their single palettes are the ones the original loads
//!   there. The `KO-2` triangles select row 1 likewise and draw with row 0.
//! - The children update in creation order and the fracture updates after
//!   the fields. The original updates them in callback slot order, which can
//!   differ when a slot is reused (slot order).

mod data;

use super::frames::continued;
use super::re_do::{capture_world, clip, gray, sprite};
use crate::native::native;
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Trig};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{
        EffectAsset, LmdGeometry, LmdSource, MeshSource, SpriteFrames, SpriteSource, SpriteTextures,
    },
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        CameraOffset, CameraRecipe, EffectAnchor, EffectOperation, MeshAssetId, PointSelection,
        SoundRecipe, SpriteAssetId,
    },
    schema::{EffectScript, EffectScriptEntry},
    table::TexturedFace,
};
use lifestream_render::model::ModelDepth;

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;
use std::borrow::Cow;

const ICE_FIELD_SOUND: u16 = 0x189;
const BREAK_SOUND: u16 = 0x18a;

/// Declares an additive ice field triangle from [`data::FACES`].
///
/// Descriptor flags `0x7c39` select the additive blend of the triangles.
macro_rules! face {
    ($index:literal) => {
        EffectAsset::Lmd(LmdSource {
            asset: MeshAssetId(FACE_BASE + $index),
            mesh: LmdGeometry::Table(&data::FACES[$index]),
            uv_size: None,
            held_quads: 0,
            texture: Some("ff7/data/battle/special/nadare/ko-2.tex"),
            shape: None,
            scale: 1.0,
            blend: EffectBlend::Additive,
            depth: ModelDepth::Automatic,
            palette: 0,
        })
    };
}

/// Declares the snow wall meshes, the ice field triangles, the sprite banks and the dispatch entry.
///
/// The wall descriptors have multiplier 25; descriptor flags `0x40b4` keep
/// the loaded unblended material and `0x40b1` select the additive blend.
/// Sprite descriptors have flags `0x2a39` (additive). `JO_A` draws from stage
/// page `seffect1`: packed palette `0x7947 >> 6 = 485`, less the palette
/// origin 480, selects row 5.
pub(crate) static NADARE: EffectScript = EffectScript {
    name: "nadare",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            cull: false,
            ..MeshSource::new(
                WALL.0,
                "ff7/data/battle/nadare1.rsd",
                MeshBlend::Fixed(EffectBlend::Opaque),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            cull: false,
            ..MeshSource::new(
                WALL_FADE.0,
                "ff7/data/battle/nadare1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Sprite(SpriteSource::new(
            BURST.0,
            "ff7/data/battle/special/nadare/baku1.s",
            SpriteTextures::Single("ff7/data/battle/special/nadare/baku1.tex"),
            SpriteFrames::Range { start: 0, end: 16 },
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            HIT.0,
            "ff7/data/battle/special/nadare/hit1.s",
            SpriteTextures::Single("ff7/data/battle/special/nadare/hit1.tex"),
            SpriteFrames::Range { start: 0, end: 12 },
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource {
            palette: FLAKE_PALETTE,
            ..SpriteSource::new(
                FLAKE.0,
                "ff7/data/battle/special/nadare/jo_a.s",
                SpriteTextures::Single("ff7/data/battle/seffect1.tex"),
                SpriteFrames::Range { start: 0, end: 8 },
                EffectBlend::Additive,
            )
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
        face!(20),
        face!(21),
        face!(22),
        face!(23),
        face!(24),
        face!(25),
        face!(26),
        face!(27),
        face!(28),
        face!(29),
        face!(30),
        face!(31),
        face!(32),
        face!(33),
        face!(34),
        face!(35),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Identifies the unblended snow wall mesh.
const WALL: MeshAssetId = MeshAssetId(0);
/// Identifies the additive snow wall mesh of the last eight wall ages.
const WALL_FADE: MeshAssetId = MeshAssetId(1);
/// Defines the mesh identity of ice field triangle 0; triangle `i` uses `FACE_BASE + i`.
const FACE_BASE: usize = 2;
/// Identifies the `BAKU1` burst bank.
const BURST: SpriteAssetId = SpriteAssetId(0);
/// Identifies the `HIT1` spark bank.
const HIT: SpriteAssetId = SpriteAssetId(1);
/// Identifies the `JO_A` flake bank.
const FLAKE: SpriteAssetId = SpriteAssetId(2);
/// Defines the `JO_A` palette row of stage page `seffect1`.
const FLAKE_PALETTE: u8 = 5;

/// Defines the owner age at which the root returns.
const OWNER_TICKS: u32 = 100;
/// Defines the owner age that starts the fields and the fracture.
const FIELD_AGE: u32 = 40;
/// Defines the first owner age that starts sparks.
const SPARK_AGE: u32 = 87;
/// Defines the owner age that reveals every result.
const REVEAL_AGE: u32 = 90;
/// Defines the snow wall lifetime.
const WALL_TICKS: i32 = 50;
/// Defines the wall age that switches to the additive mesh.
const WALL_FADE_AGE: i32 = 42;
/// Defines the lifetime of a field and of the fracture.
const FIELD_TICKS: i32 = 60;

/// Defines the triangle faces of an ice field.
const FACES: usize = 36;
/// Continuity key of the snow wall.
const WALL_KEY: u16 = 0;
/// Continuity keys of the ice faces, [`FACES`] per field.
const FACE_KEY: u16 = 1;
/// First continuity key of the sprites, above every face key.
const SPRITE_KEY: u16 = 0x400;
/// Defines the fracture age that frees the first triangles.
const BREAK_AGE: i32 = 30;
/// Defines the burst lifetime, one tick per `BAKU1` group.
const BURST_TICKS: i32 = 16;
/// Defines the spark lifetime, one tick per `HIT1` group.
const HIT_TICKS: i32 = 12;
/// Defines the flake lifetime, one tick per `JO_A` group.
const FLAKE_TICKS: i32 = 8;

/// Plays the owner timeline and every child of the cast.
///
/// Action bindings must supply the acting actor's attachment selector 9 and
/// each recipient's attachment selector 0.
#[derive(Clone)]
struct Nadare {
    /// Direction `d`, saved on age 0.
    direction: i32,
    /// Wall native Z, Z velocity and age, or `None` once it ends.
    wall: Option<(i32, i32, i32)>,
    /// Live ice fields: native recipient point and age.
    fields: Vec<(IVec3, i32)>,
    /// Fracture age, or `None` before age 40 and after it ends.
    fracture: Option<i32>,
    /// Triangle indices in fracture rank order.
    order: Vec<usize>,
    /// Native Y displacement of each triangle, in face order.
    drops: Vec<i32>,
    /// Gray of each triangle, in face order.
    grays: Vec<i32>,
    /// Live sprites: bank, native point, native velocity, age and continuity key.
    sprites: Vec<(SpriteAssetId, IVec3, IVec3, i32, u16)>,
    /// Continuity key of the next started sprite.
    keys: u16,
}

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: Nadare = Nadare {
    direction: 1,
    wall: None,
    fields: Vec::new(),
    fracture: None,
    order: Vec::new(),
    drops: Vec::new(),
    grays: Vec::new(),
    sprites: Vec::new(),
    keys: SPRITE_KEY,
};

/// Returns the fracture rank order: highest first-corner native Y first, lower face index first on ties.
fn fracture_order() -> Vec<usize> {
    let mut order: Vec<(usize, i32)> = data::FACES
        .iter()
        .enumerate()
        .map(|(index, face)| {
            let y = match face.textured.first() {
                Some(TexturedFace::Triangle { vertices, .. }) => vertices
                    .first()
                    .and_then(|vertex| face.positions.get(usize::from(*vertex)))
                    .map(|position| i32::from(position[1]))
                    .unwrap_or_default(),
                _ => 0,
            };
            (index, y)
        })
        .collect();
    // The sort is stable, so equal heights keep ascending face order.
    order.sort_by_key(|b| std::cmp::Reverse(b.1));
    order.into_iter().map(|(index, _)| index).collect()
}

/// Builds the focus track of the wall: native Y `+0x40` on even ages and `-0x40` on odd ages.
fn wall_shake() -> EffectOperation {
    let samples = (0..WALL_TICKS)
        .map(|age| CameraOffset {
            // Native Y +0x40 points down, so Bevy Y moves by -0x40 * 0.01 = -0.64.
            focus: Vec3::new(0.0, if age % 2 == 0 { -0.64 } else { 0.64 }, 0.0),
            ..CameraOffset::ZERO
        })
        .collect::<Vec<_>>();
    EffectOperation::Camera(CameraRecipe {
        ticks: samples.len() as u16,
        samples: Cow::Owned(samples),
    })
}

/// Lists the native attachment selector 0 point of every bound recipient.
fn recipient_points(context: &EffectContext) -> Vec<IVec3> {
    context
        .recipient_points
        .iter()
        .flatten()
        .filter_map(|point| point.attachments.first().cloned().flatten())
        .map(native)
        .collect()
}

impl Nadare {
    /// Starts the wall and saves the direction on age 0.
    fn start(&mut self, context: &EffectContext) -> Result<()> {
        let source = context
            .source
            .as_ref()
            .and_then(|source| source.attachments.get(9).cloned().flatten())
            .map(native)
            .context("nadare requires the acting actor's attachment selector 9")?;
        let points = recipient_points(context);
        let count = i32::try_from(points.len()).unwrap_or(i32::MAX).max(1);
        // The original sums the points and divides with truncation.
        let center = points.iter().fold(IVec3::ZERO, |sum, point| sum + *point) / count;
        self.direction = if center.z < source.z { -1 } else { 1 };
        self.wall = Some((-0x2000 * self.direction, 1000 * self.direction, 0));
        self.order = fracture_order();
        self.drops = vec![0; data::FACES.len()];
        self.grays = vec![128; data::FACES.len()];
        Ok(())
    }

    /// Draws and moves the wall and starts its bursts.
    fn wall(&mut self, context: &mut EffectContext, operations: &mut Vec<EffectOperation>) {
        let Some((z, velocity, age)) = self.wall else {
            return;
        };
        let rotation = Some(euler_yxz(IVec3::new(0, -0x400 * self.direction, 0)));
        let axes = Vec3::new(
            (0x2000 + 300 * age) as f32,
            (400 * age) as f32,
            0x5000 as f32,
        );
        let point = IVec3::new(0, 0, z);
        // The wall keeps one key across its switch to the fading mesh.
        if age < WALL_FADE_AGE {
            operations.push(continued(
                clip(
                    WALL,
                    point,
                    rotation,
                    axes,
                    color::keep(color::modulation(128)),
                ),
                WALL_KEY,
            ));
        } else {
            let control = color::keep(color::modulation(16 * (WALL_TICKS - age)));
            operations.push(continued(
                clip(WALL_FADE, point, rotation, axes, control),
                WALL_KEY,
            ));
        }
        if age < 15 {
            for _ in 0..6 {
                let x = context.random.random_range(0..0x4000) - 0x2000;
                let step = IVec3::new(0, -100, 900 * self.direction);
                self.sprites
                    .push((BURST, IVec3::new(x, 0, z), step, 0, self.keys));
                self.keys = self.keys.wrapping_add(1);
            }
        }
        let next = age + 1;
        self.wall =
            (next < WALL_TICKS).then_some((z + velocity, velocity - 15 * self.direction, next));
    }

    /// Draws the fields, starts their flakes and advances the fracture.
    fn fields(&mut self, context: &mut EffectContext, operations: &mut Vec<EffectOperation>) {
        // Every field starts on the same tick and lives as long, so its index stays stable.
        for (field, (point, age)) in self.fields.iter_mut().enumerate() {
            for (index, (drop, shade)) in self.drops.iter().zip(&self.grays).enumerate() {
                // Root Q12 scale 0x1400 also scales the displacement: 40 * 1.25 = 50 per step.
                let offset = IVec3::new(0, drop * 5 / 4, 0);
                operations.push(continued(
                    clip(
                        MeshAssetId(FACE_BASE + index),
                        *point + offset,
                        Some(Quat::IDENTITY),
                        Vec3::splat(0x1400 as f32),
                        color::keep(color::modulation(*shade)),
                    ),
                    FACE_KEY + (FACES * field + index) as u16,
                ));
            }
            if (BREAK_AGE..48).contains(age) {
                let angle = context.random.random_range(0..0x1000);
                let rise = context.random.random_range(0..400);
                let flake = IVec3::new(
                    point.x + Trig::F64RoundMasked.sin(Angle(angle)).mul(700),
                    -90 * (*age - BREAK_AGE) - 200 + rise,
                    point.z + Trig::F64RoundMasked.cos(Angle(angle)).mul(700),
                );
                self.sprites
                    .push((FLAKE, flake, IVec3::new(0, 80, 0), 0, self.keys));
                self.keys = self.keys.wrapping_add(1);
            }
            *age += 1;
        }
        self.fields.retain(|(_, age)| *age < FIELD_TICKS);
        let Some(age) = self.fracture else {
            return;
        };
        if age >= BREAK_AGE {
            let freed = (2 * (age - BREAK_AGE + 1)).min(36) as usize;
            for index in self.order.iter().take(freed) {
                if let Some(drop) = self.drops.get_mut(*index) {
                    *drop += 40;
                }
                if let Some(shade) = self.grays.get_mut(*index) {
                    *shade = (*shade - 16).max(0);
                }
            }
        }
        let next = age + 1;
        self.fracture = (next < FIELD_TICKS).then_some(next);
    }

    /// Draws and moves the sprites.
    fn sprites(&mut self, operations: &mut Vec<EffectOperation>) {
        for (bank, point, velocity, age, key) in &mut self.sprites {
            let scale = match bank.0 {
                0 => 0x3000,
                1 => 0x1800,
                _ => 0x2000,
            };
            let palette = if *bank == FLAKE { FLAKE_PALETTE } else { 0 };
            operations.push(continued(
                sprite(
                    *bank,
                    palette,
                    *age as usize,
                    *point,
                    0.0,
                    scale,
                    0,
                    gray(128),
                ),
                *key,
            ));
            *point += *velocity;
            *age += 1;
        }
        self.sprites.retain(|(bank, _, _, age, _)| {
            *age < match bank.0 {
                0 => BURST_TICKS,
                1 => HIT_TICKS,
                _ => FLAKE_TICKS,
            }
        });
    }
}

impl EffectBehavior for Nadare {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let mut operations = Vec::new();
        if age == 0 {
            self.start(context)?;
            operations.push(capture_world());
            operations.push(EffectOperation::sound(SoundRecipe::at(
                0x18b,
                EffectAnchor::source(PointSelection::Attachment(0)),
            )));
        }
        // The focus offset of wall age a reaches the view on tick a + 1.
        if age == 1 {
            operations.push(wall_shake());
        }
        if age == FIELD_AGE {
            for point in recipient_points(context) {
                self.fields.push((point, 0));
            }
            self.fracture = Some(0);
            operations.push(EffectOperation::sound(SoundRecipe::center(ICE_FIELD_SOUND)));
        }
        if age == FIELD_AGE + BREAK_AGE as u32 {
            operations.push(EffectOperation::sound(SoundRecipe::center(BREAK_SOUND)));
        }
        if (SPARK_AGE..SPARK_AGE + 7).contains(&age) {
            for point in recipient_points(context) {
                let jitter = IVec3::new(
                    context.random.random_range(0..600) - 300,
                    context.random.random_range(0..600) - 300,
                    context.random.random_range(0..600) - 300,
                );
                self.sprites
                    .push((HIT, point + jitter, IVec3::ZERO, 0, self.keys));
                self.keys = self.keys.wrapping_add(1);
            }
        }
        self.wall(context, &mut operations);
        self.fields(context, &mut operations);
        self.sprites(&mut operations);
        let mut root = context.branch(None, 0);
        root.start_all(operations)?;
        if age == REVEAL_AGE {
            context.reveal_recipients()?;
        }
        let done = age + 1 >= OWNER_TICKS
            && self.wall.is_none()
            && self.fields.is_empty()
            && self.fracture.is_none()
            && self.sprites.is_empty();
        Ok(Flow::until(done))
    }
}
