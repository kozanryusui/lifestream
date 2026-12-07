//! Defines TRIANGLE, an electric triangle that flies to each recipient and strikes it with lightning.
//!
//! Triangle Attack plays [`TRIANGLE`](crate::enemy::triangle::TRIANGLE) (enemy effect `0x27`).
//! [`Triangle`] plays sound `0xff` at the acting enemy on age 0 and starts a branch for each result
//! recipient, four ticks apart. Each branch saves the recipient's attachment selector 0 point `T`
//! on its age 0. Every child draws at fixed native points.
//!
//! # Recipient branch timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Starts the triangle assembly at native `(0, -600, -1700)`. |
//! | 38 | Starts the electric meshes and the `KOU` flash at `T`; mixes the arena to stage color `(0x20, 0, 0)` over 10 ticks. |
//! | 59..=62 | Starts a `HIT1..4` spark and two `JO_C01` sparks near `T` per tick. |
//! | 60 | Starts the `HIKARI` light at `T`. |
//! | 63 | Reveals the recipient's result and plays sound `0x95` at it. |
//! | 80 | Returns the arena colors over 10 ticks; the branch ends. |
//!
//! # Assembly
//!
//! The assembly lives 40 ticks. It draws on even ages 0..=14 and on every age
//! 15..=39, turned by native Euler `(s, s + 0x800, 0)` (Z, then X, then Y
//! turns) at a signed uniform Q12 scale `k` that starts at `0x6000`:
//!
//! - `ELETRI1..6`, selected by `age % 6`, with control `I`;
//! - `TRI` and `KAKU` with inverse control `0x1000 - 32 * I`;
//! - three more `KAKU` turned first by Euler `(0x4d8, 0x555 * j, 0)` for
//!   `j = 0..=2`, then by the assembly turn.
//!
//! After each age, drawn or not: ages 0..=14 add 8 to `I`; ages 15..=19 move
//! the assembly by `(trunc((T.x - 0) / 5), -280, trunc((T.z + 1700) / 5))`
//! and add `0x80` to `s`; ages 20..=24 add `0x80` to `s`; ages 25..=39 add
//! `0x100` to `s`, subtract 2000 from `k`, add 80 to native Y and subtract 4
//! from `I`. The scale turns negative on age 38, which reflects the meshes.
//!
//! # Children at the recipient
//!
//! | Child | Behavior |
//! | --- | --- |
//! | Electric | Twenty ticks at `(T.x, 0, T.z)`: `ELEC1..4` by `age & 3`, drawn turned by native Y `0x40 * age` at Q12 scale `(0x3000, 0x2000, 0x3000)` and by `-0x40 * age` at `(0x5000, 0x2000, 0x5000)`, with control `4 * J`. `J` rises by 1 after draws 0..=7 and falls by 1 after draws 13..=19. |
//! | `KOU` | Twenty ticks at `T`: group `age & 1` at Q12 scale `sin(102 * age) * 4`, raw gray 128. After draws 0..=11 it starts a `T_1` or `T_2` sheet (random) that draws from the next tick at `T`: camera-facing, Q12 scale `0x3000`, rolled by `q[age] * 340 - 100 + r % 200` with `q = [2, 8, 5, 0, 3, 10, 1, 4, 6, 11, 7, 9]`, playing its 14 groups once at raw gray 128. |
//! | Sparks | Camera-facing at Q12 scale `0x2000`, playing their groups once. `HIT1..4` (random) at `T` plus `[-300, 299]` per axis, raw gray 96; `JO_C01` at `T` plus `[-800, 799]` per axis, raw gray 64. |
//! | `HIKARI` | Sixteen ticks at `T`, turned by native Euler `(-0x400, 0, 0)`, uniform Q12 scale `0x800 + 600 * age`, inverse control `age << 8`. |
//!
//! Mesh controls follow [`color::modulation`] and [`color::inverse_level`].
//!
//! Every battle frame starts with a black packed tint, and no worker of
//! this effect sets another one, so meshes that keep the current tint draw
//! with black. A black tint leaves the control factor as the only color
//! change.
//!
//! # Differences
//!
//! - The original keeps `I` and `J` in words that no cast resets and that
//!   every recipient branch changes, so later casts and later recipients
//!   start from other values. Each branch here starts both at zero (shared
//!   state between casts and between recipient branches).
//! - Children update in callback slot order. Lifestream updates them in
//!   creation order and starts primary children on their birth tick (slot
//!   order).

use super::frames::{continued, world_frame, MeshDraw, SpriteDraw, WORLD};
use crate::native::{native, world, wrap};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        ArenaFadeRecipe, ArenaTarget, EffectAnchor, EffectOperation, MeshAssetId,
        ParticleDistribution, ParticleRecipe, PointSelection, SoundRecipe, SpriteAngle,
        SpriteAssetId, SpriteChoice, SpriteColor, SpritePlayback, SpriteRecipe, SpriteRotation,
        SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;
use std::borrow::Cow;

/// Declares the TRIANGLE meshes, sprite banks and dispatch entry.
///
/// Mesh descriptors have flags `0x00b1` (additive) and multiplier 25; the
/// `ELETRI`, `TRI`, `KAKU` and `ELEC2..4` descriptors resolve at the battle
/// root, and the `ELETRI` images `E1..E6` in the effect folder. Sprite
/// descriptors have flags `0x2a39` (additive). Packed palettes select rows
/// `(palette >> 6) - 480`: `0x7848` row 1 (`HIT`), `0x7908` row 4 (`KOU`),
/// `0x7888` row 2 (`T_1`, `T_2`) and `0x7e07` row 24 (`JO_C01` on `SEFFECT3`).
pub(crate) static TRIANGLE: EffectScript = EffectScript {
    name: "triangle",
    assets: &[
        eletri(ELETRI[0].0, "ff7/data/battle/eletri1.rsd"),
        eletri(ELETRI[1].0, "ff7/data/battle/eletri2.rsd"),
        eletri(ELETRI[2].0, "ff7/data/battle/eletri3.rsd"),
        eletri(ELETRI[3].0, "ff7/data/battle/eletri4.rsd"),
        eletri(ELETRI[4].0, "ff7/data/battle/eletri5.rsd"),
        eletri(ELETRI[5].0, "ff7/data/battle/eletri6.rsd"),
        mesh(TRI.0, "ff7/data/battle/tri.rsd"),
        mesh(KAKU.0, "ff7/data/battle/kaku.rsd"),
        mesh(HIKARI.0, "ff7/data/battle/special/triangle/hikari.rsd"),
        mesh(ELEC[0].0, "ff7/data/battle/special/triangle/elec1.rsd"),
        mesh(ELEC[1].0, "ff7/data/battle/elec2.rsd"),
        mesh(ELEC[2].0, "ff7/data/battle/elec3.rsd"),
        mesh(ELEC[3].0, "ff7/data/battle/elec4.rsd"),
        sprite(
            HIT[0].0,
            "ff7/data/battle/special/triangle/hit1.s",
            TRI01,
            12,
        ),
        sprite(
            HIT[1].0,
            "ff7/data/battle/special/triangle/hit2.s",
            TRI01,
            12,
        ),
        sprite(
            HIT[2].0,
            "ff7/data/battle/special/triangle/hit3.s",
            TRI01,
            12,
        ),
        sprite(
            HIT[3].0,
            "ff7/data/battle/special/triangle/hit4.s",
            TRI01,
            12,
        ),
        sprite(
            SPARK.0,
            "ff7/data/battle/special/triangle/jo_c01.s",
            SEFFECT3,
            8,
        ),
        sprite(SHEETS[0].0, "ff7/data/battle/t_1.s", TRI02, 14),
        sprite(SHEETS[1].0, "ff7/data/battle/t_2.s", TRI02, 14),
        sprite(KOU.0, "ff7/data/battle/special/triangle/kou.s", TRI01, 2),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Defines the `TRI01` texture page.
const TRI01: &str = "ff7/data/battle/tri01.tex";
/// Defines the `TRI02` texture page.
const TRI02: &str = "ff7/data/battle/tri02.tex";
/// Defines the stage page that `JO_C01` draws.
const SEFFECT3: &str = "ff7/data/battle/seffect3.tex";

/// Declares an additive mesh.
const fn mesh(asset: usize, descriptor: &'static str) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale: 25.0,
        ..MeshSource::new(asset, descriptor, MeshBlend::Fixed(EffectBlend::Additive))
    })
}

/// Declares an additive `ELETRI` mesh whose images resolve in the effect folder.
const fn eletri(asset: usize, descriptor: &'static str) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale: 25.0,
        texture_directory: Some("ff7/data/battle/special/triangle"),
        ..MeshSource::new(asset, descriptor, MeshBlend::Fixed(EffectBlend::Additive))
    })
}

/// Declares a sprite bank with its group count and its row in [`PALETTES`].
const fn sprite(
    asset: usize,
    table: &'static str,
    texture: &'static str,
    groups: usize,
) -> EffectAsset {
    EffectAsset::Sprite(SpriteSource {
        palette: PALETTES[asset],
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

/// Identifies the `ELETRI1..6` meshes.
const ELETRI: [MeshAssetId; 6] = [
    MeshAssetId(0),
    MeshAssetId(1),
    MeshAssetId(2),
    MeshAssetId(3),
    MeshAssetId(4),
    MeshAssetId(5),
];
/// Identifies the `TRI` mesh.
const TRI: MeshAssetId = MeshAssetId(6);
/// Identifies the `KAKU` mesh.
const KAKU: MeshAssetId = MeshAssetId(7);
/// Identifies the `HIKARI` mesh.
const HIKARI: MeshAssetId = MeshAssetId(8);
/// Identifies the `ELEC1..4` meshes.
const ELEC: [MeshAssetId; 4] = [
    MeshAssetId(9),
    MeshAssetId(10),
    MeshAssetId(11),
    MeshAssetId(12),
];
/// Identifies the `HIT1..4` banks.
const HIT: [SpriteAssetId; 4] = [
    SpriteAssetId(0),
    SpriteAssetId(1),
    SpriteAssetId(2),
    SpriteAssetId(3),
];
/// Identifies the `JO_C01` bank.
const SPARK: SpriteAssetId = SpriteAssetId(4);
/// Identifies the `T_1` and `T_2` banks.
const SHEETS: [SpriteAssetId; 2] = [SpriteAssetId(5), SpriteAssetId(6)];
/// Identifies the `KOU` bank.
const KOU: SpriteAssetId = SpriteAssetId(7);

/// Lists the palette row of each sprite bank, indexed by bank identity.
const PALETTES: [u8; 8] = [1, 1, 1, 1, 24, 2, 2, 4];

/// Lists the roll seeds of the `T_1`/`T_2` sheets by `KOU` age.
const ROLL_SEEDS: [i32; 12] = [2, 8, 5, 0, 3, 10, 1, 4, 6, 11, 7, 9];

/// Defines the native start point of the assembly.
const START: IVec3 = IVec3::new(0, -600, -1700);
/// Defines the recipient branch spacing.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);
/// Defines the branch age that ends a branch.
const BRANCH_TICKS: u32 = 81;
/// Defines the arena fade's rise and fall duration in battle frames.
const FADE_TICKS: u32 = 10;

/// Plays the recipient branches of TRIANGLE.
///
/// Action bindings must supply each recipient's attachment selector 0.
#[derive(Clone)]
struct Triangle {
    /// Branch state per recipient, created on the branch's age 0.
    targets: Vec<Option<Target>>,
}

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: Triangle = Triangle {
    targets: Vec::new(),
};

/// Stores a recipient branch's point and children.
#[derive(Clone, Default)]
struct Target {
    /// Native recipient point `T`.
    target: IVec3,
    /// Assembly state, while it lives.
    assembly: Option<Assembly>,
    /// Assembly intensity `I`.
    intensity: i32,
    /// Electric mesh age, while it lives.
    electric: Option<i32>,
    /// Electric intensity `J`.
    charge: i32,
    /// `KOU` age, while it lives.
    kou: Option<i32>,
    /// `HIKARI` age, while it lives.
    light: Option<i32>,
    /// `T_1`/`T_2` sheets that start on the next tick.
    sheets: Vec<EffectOperation>,
}

/// Continuity keys of the six assembly meshes.
const ASSEMBLY_KEY: u16 = 0;
/// Continuity keys of the two electric meshes.
const ELECTRIC_KEY: u16 = 6;
/// Continuity key of the `KOU` flash.
const KOU_KEY: u16 = 8;
/// Continuity key of the `HIKARI` mesh.
const LIGHT_KEY: u16 = 9;

/// Stores the triangle assembly.
#[derive(Clone)]
struct Assembly {
    /// Native point.
    point: IVec3,
    /// Native step of ages 15..=19.
    step: IVec3,
    /// Native angle `s`.
    seed: i32,
    /// Signed Q12 scale `k`.
    scale: i32,
    /// Assembly age.
    age: i32,
}

/// Builds a stationary sprite that plays its bank's groups once at a native point.
fn burst(bank: SpriteAssetId, point: IVec3, scale: f32, gray: f32, roll: f32) -> EffectOperation {
    let palette = PALETTES.get(bank.0).cloned().unwrap_or(0);
    let sprite = SpriteRecipe {
        anchor: EffectAnchor::frame(WORLD, world(point)).unshifted(),
        assets: SpriteChoice::Fixed(bank),
        palettes: SpriteChoice::Fixed(palette),
        playback: SpritePlayback::Bank,
        color: SpriteColor::gray(gray),
        scale: SpriteScale::uniform(scale),
        rotation: SpriteRotation {
            phase: SpriteAngle::Fixed { angle: roll },
            speed: 0.0,
        },
        ..SpriteRecipe::DEFAULT
    };
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite,
        count: 1,
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: Vec3::ZERO },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        ..ParticleRecipe::DEFAULT
    })
}

/// Returns a native offset with each axis in `-half..half`.
fn jitter(context: &mut EffectContext, half: i32) -> IVec3 {
    IVec3::new(
        context.random.random_range(-half..half),
        context.random.random_range(-half..half),
        context.random.random_range(-half..half),
    )
}

impl Target {
    /// Draws and updates the branch's children for branch age `age` and returns the branch operations.
    fn tick(&mut self, age: u32, context: &mut EffectContext) -> Vec<EffectOperation> {
        // Sheets are actor-pool children of the previous tick's `KOU` draw.
        let mut operations: Vec<EffectOperation> = self.sheets.drain(..).collect();
        if age == 0 {
            let difference = self.target - START;
            self.assembly = Some(Assembly {
                point: START,
                // Division truncates toward zero; the Y step is (-2000 - -600) / 5.
                step: IVec3::new(difference.x / 5, -280, difference.z / 5),
                seed: 0,
                scale: 0x6000,
                age: 0,
            });
        }
        if age == 38 {
            self.electric = Some(0);
            self.kou = Some(0);
            // Stage fade 0x1000 over 10 ticks, held until the request at age 79
            // returns it over 10 ticks.
            let samples = (0..42 + FADE_TICKS)
                .map(|tick| {
                    let rise = (tick + 1).min(FADE_TICKS) as f32 / FADE_TICKS as f32;
                    let fall = 1.0 - tick.saturating_sub(41) as f32 / FADE_TICKS as f32;
                    rise.min(fall)
                })
                .collect();
            operations.push(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(samples),
                    color: color::flat_rgb(IVec3::new(0x20, 0, 0)),
                },
                target: ArenaTarget::Mix,
            });
        }
        if (59..=62).contains(&age) {
            let bank = HIT
                .get(context.random.random_range(0..4))
                .cloned()
                .unwrap_or(SpriteAssetId(0));
            let point = self.target + jitter(context, 300);
            operations.push(burst(bank, point, 2.0, color::modulation(96), 0.0));
            for _ in 0..2 {
                let point = self.target + jitter(context, 800);
                operations.push(burst(SPARK, point, 2.0, color::modulation(64), 0.0));
            }
        }
        if age == 60 {
            self.light = Some(0);
        }
        if age == 63 {
            operations.push(EffectOperation::RevealRecipient);
            operations.push(EffectOperation::sound(SoundRecipe::at(
                0x95,
                EffectAnchor::recipient(PointSelection::Attachment(0)),
            )));
        }
        operations.extend(self.draw_assembly());
        operations.extend(self.draw_electric());
        operations.extend(self.draw_kou(context));
        if let Some(age) = self.light {
            operations.push(continued(
                MeshDraw {
                    mesh: HIKARI,
                    point: self.target,
                    rotation: euler_yxz(IVec3::new(-0x400, 0, 0)),
                    scale: Vec3::splat(Q12(0x800 + 600 * age).to_f32()),
                    factor: color::inverse_level(age << 8),
                }
                .operation(),
                LIGHT_KEY,
            ));
            self.light = (age < 15).then_some(age + 1);
        }
        operations
    }

    /// Draws and updates the assembly.
    fn draw_assembly(&mut self) -> Vec<EffectOperation> {
        let mut operations = Vec::new();
        let Some(assembly) = self.assembly.as_mut() else {
            return operations;
        };
        let age = assembly.age;
        if age > 14 || age % 2 == 0 {
            let root = euler_yxz(IVec3::new(assembly.seed, assembly.seed + 0x800, 0));
            let scale = Vec3::splat(Q12(assembly.scale).to_f32());
            let fade = color::inverse_level(0x1000 - 32 * self.intensity);
            let eletri = ELETRI
                .get((age % 6) as usize)
                .cloned()
                .unwrap_or(MeshAssetId(0));
            let mut draws = vec![
                (eletri, root, color::modulation(self.intensity)),
                (TRI, root, fade),
                (KAKU, root, fade),
            ];
            for j in 0..3 {
                draws.push((
                    KAKU,
                    root * euler_yxz(IVec3::new(0x4d8, 0x555 * j, 0)),
                    fade,
                ));
            }
            for (key, (mesh, rotation, factor)) in (ASSEMBLY_KEY..).zip(draws) {
                operations.push(continued(
                    MeshDraw {
                        mesh,
                        point: assembly.point,
                        rotation,
                        scale,
                        factor,
                    }
                    .operation(),
                    key,
                ));
            }
        }
        if age < 15 {
            self.intensity += 8;
        }
        if (15..20).contains(&age) {
            assembly.point = wrap(assembly.point + assembly.step);
            assembly.seed += 0x80;
        }
        if (20..25).contains(&age) {
            assembly.seed += 0x80;
        }
        if age >= 25 {
            assembly.seed += 0x100;
            assembly.scale -= 2000;
            assembly.point.y += 80;
            self.intensity -= 4;
        }
        assembly.age += 1;
        if assembly.age == 40 {
            self.assembly = None;
        }
        operations
    }

    /// Draws and updates the electric meshes.
    fn draw_electric(&mut self) -> Vec<EffectOperation> {
        let Some(age) = self.electric else {
            return Vec::new();
        };
        let mesh = ELEC
            .get((age & 3) as usize)
            .cloned()
            .unwrap_or(MeshAssetId(9));
        let point = self.target.with_y(0);
        let factor = color::modulation(4 * self.charge);
        let operations = [
            (ELECTRIC_KEY, 0x40 * age, 0x3000),
            (ELECTRIC_KEY + 1, -0x40 * age, 0x5000),
        ]
        .into_iter()
        .map(|(key, angle, width)| {
            let width = Q12(width).to_f32();
            continued(
                MeshDraw {
                    mesh,
                    point,
                    rotation: euler_yxz(IVec3::new(0, angle, 0)),
                    // Native Q12 Y scale 0x2000 is 2.0.
                    scale: Vec3::new(width, 2.0, width),
                    factor,
                }
                .operation(),
                key,
            )
        })
        .collect();
        if age < 8 {
            self.charge += 1;
        }
        if age >= 13 {
            self.charge -= 1;
        }
        self.electric = (age < 19).then_some(age + 1);
        operations
    }

    /// Draws and updates the `KOU` flash and starts its sheets.
    fn draw_kou(&mut self, context: &mut EffectContext) -> Vec<EffectOperation> {
        let mut operations = Vec::new();
        let Some(age) = self.kou else {
            return operations;
        };
        let scale = Q12(Trig::F64RoundMasked.sin(Angle(102 * age)).0 * 4).to_f32();
        if scale > 0.0 {
            operations.push(continued(
                SpriteDraw::facing(
                    KOU,
                    PALETTES[KOU.0],
                    (age & 1) as usize,
                    self.target,
                    scale,
                    1.0,
                )
                .operation(),
                KOU_KEY,
            ));
        }
        if let Some(seed) = ROLL_SEEDS.get(age as usize) {
            let angle = seed * 340 - 100 + context.random.random_range(0..200);
            let bank = SHEETS
                .get(context.random.random_range(0..2))
                .cloned()
                .unwrap_or(SpriteAssetId(5));
            // Native view Y reverses, so a native roll turns negative camera-local Z.
            let roll = -Angle(angle).radians();
            self.sheets.push(burst(bank, self.target, 3.0, 1.0, roll));
        }
        self.kou = (age < 19).then_some(age + 1);
        operations
    }
}

impl EffectBehavior for Triangle {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            self.targets = vec![None; context.recipients];
            let mut root = context.branch(None, 0);
            root.start(world_frame())?;
            root.start(EffectOperation::sound(SoundRecipe::at(
                0xff,
                EffectAnchor::source(PointSelection::Attachment(0)),
            )))?;
        }
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            if age == 0 {
                let target = context
                    .recipient_points
                    .get(recipient)
                    .and_then(|point| point.as_ref())
                    .and_then(|point| point.attachments.first().cloned().flatten())
                    .context("triangle requires the recipient's attachment selector 0")?;
                if let Some(slot) = self.targets.get_mut(recipient) {
                    *slot = Some(Target {
                        target: native(target),
                        ..Target::default()
                    });
                }
            }
            let Some(mut state) = self.targets.get_mut(recipient).and_then(Option::take) else {
                continue;
            };
            let operations = state.tick(age, context);
            if let Some(slot) = self.targets.get_mut(recipient) {
                *slot = Some(state);
            }
            let mut branch = context.branch(Some(recipient), 0);
            branch.start_all(operations)?;
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)?,
        ))
    }
}
