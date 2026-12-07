//! Defines Toy Soldier's marching `TOYDAT` model, its muzzle flashes and the recipient hits.
//!
//! [`ToySoldier`] shows `TOYDAT` native `330` units from the source's first
//! attachment toward the target-mask center, on the ground and facing the
//! center. The model marches toward the center, fires a burst of `SEFFECT1`
//! flashes along its row of soldiers, and every recipient shows hit mark
//! `0x29` and reveals its result.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Captures the center, the spawn point and the heading. |
//! | 4 | Shows `TOYDAT` at the spawn point; its stream fades it in and loops motion 0. |
//! | 26..=38 | Moves the model native `45` toward the center on each age. |
//! | 28, 33, 38 | Plays sound `0xcc` at the model. |
//! | 58 | Plays sound `0x1c6` at the model; starts the flash burst. |
//! | 58..=62 | Each of six flash cells selects a flash and draws it on the next two ages. |
//! | 60 | Reveals every recipient; each recipient shows hit mark `0x29`, mirrored at random. |
//! | 70..=85 | The model fades out over 14 frames and ends. |
//! | 75 | Returns. |
//!
//! # Flash cells
//!
//! Cell `i` sits at native `(x_i, -50, -110)` in the model's axes scaled by 4,
//! with `x_i` in `-200, -110, -20, 70, 160, 250`. The flashes face the camera
//! at their unscaled size. On each burst age `0..=4`, a waiting cell selects
//! a flash when a random bit is set or the age exceeds 2; it draws on the next
//! two burst ages that remain. The flash takes U `(random % 6 + 1) * 32` on
//! texture row 32 and palette word `0x7a87`.
//!
//! # Allowed differences
//!
//! - Shared-buffer side effects between casts (AGENTS.md category): the
//!   original keeps the six cell states in executable data and never resets
//!   them, so a cell that selects on burst age 3 or later keeps a flash for the
//!   next cast, and other cells stay empty on later casts. Lifestream starts
//!   every cast with six waiting cells.

use crate::native::{native, world};
use lifestream_fixed::{Angle, Trig};

use lifestream_battle::authoring::asset::{palette_row, EffectBlend};
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{AtlasSource, AtlasVariant, EffectAsset, ModelSource},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        ActorVisual, EffectAnchor, EffectOperation, FrameHeading, FrameRecipe, FrameSlot,
        ModelAssetId, ModelRecipe, ModelSlot, PointSelection, SoundRecipe, SpriteAssetId,
        SpriteChoice, SpritePlayback, SpriteRecipe,
    },
    schema::{EffectScript, EffectScriptEntry},
};
use lifestream_render::model::ModelDepth;

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;
use std::borrow::Cow;

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F32Round;

/// Identifies the frame at the target-mask center in world axes.
const CENTER: usize = 0;

/// Declares the `TOYDAT` package and the six `SEFFECT1` flash cells.
pub(crate) static TOY_SOLDIER: EffectScript = EffectScript {
    name: "toydat",
    assets: &[
        EffectAsset::Model(ModelSource {
            asset: ModelAssetId(0),
            prefix: "ff7/data/battle/toydat",
        }),
        EffectAsset::Atlas(AtlasSource {
            texture: "ff7/data/battle/seffect1.tex",
            blend: EffectBlend::Additive,
            depth: ModelDepth::Automatic,
            // Native corner (-16, -16) and extent 31 multiply by 8 * 0.01; Bevy Y points up.
            origin: Vec2::new(-1.28, 1.28),
            size: Vec2::splat(2.48),
            uv_size: Vec2::new(30.0, 30.0),
            variants: &[
                AtlasVariant {
                    asset: SpriteAssetId(0),
                    frames: &[[32, 32]],
                },
                AtlasVariant {
                    asset: SpriteAssetId(1),
                    frames: &[[64, 32]],
                },
                AtlasVariant {
                    asset: SpriteAssetId(2),
                    frames: &[[96, 32]],
                },
                AtlasVariant {
                    asset: SpriteAssetId(3),
                    frames: &[[128, 32]],
                },
                AtlasVariant {
                    asset: SpriteAssetId(4),
                    frames: &[[160, 32]],
                },
                AtlasVariant {
                    asset: SpriteAssetId(5),
                    frames: &[[192, 32]],
                },
            ],
            palettes: &[FLASH_PALETTE],
        }),
    ],
    entries: &EffectScriptEntry::start(&TOY_SOLDIER_START),
};

/// Supplies the state cloned at each Toy Soldier invocation.
static TOY_SOLDIER_START: ToySoldier = ToySoldier {
    spawn: IVec3::ZERO,
    step: IVec3::ZERO,
    yaw: 0,
    flashes: Vec::new(),
};

/// Plays the marching model, its flash burst and the recipient hits.
///
/// Action bindings must supply the source's pose and at least one recipient.
#[derive(Clone)]
struct ToySoldier {
    /// Invocation-owned native spawn offset from the center, captured on age 0.
    spawn: IVec3,
    /// Invocation-owned native X/Z step per marching age, captured on age 0.
    step: IVec3,
    /// Invocation-owned native model yaw, captured on age 0.
    yaw: i32,
    /// Invocation-owned flash draws `(burst age, cell, flash, draws)`, chosen on age 58.
    flashes: Vec<(u32, usize, usize, u16)>,
}

/// Defines the age that shows the model.
const MODEL_AGE: u32 = 4;

/// Defines the model lifetime: event 2 at age 70, then a 14-frame fade and its cleanup frame.
const MODEL_TICKS: u16 = 82;

/// Defines the first and last marching ages.
const MARCH: (u32, u32) = (26, 38);

/// Defines the age that starts the flash burst.
const BURST_AGE: u32 = 58;

/// Defines the burst ages `0..=4` of the flash worker.
const BURST_AGES: u32 = 5;

/// Defines the age that reveals the recipients.
const REVEAL_AGE: u32 = 60;

/// Defines the return age: the owner retires after age 74.
const LAST_AGE: u32 = 75;

/// Defines the flash palette row.
const FLASH_PALETTE: u8 = palette_row(0x7a87);

/// Lists the native X offsets of the six flash cells.
const CELLS: [i32; 6] = [-200, -110, -20, 70, 160, 250];

impl ToySoldier {
    /// Returns the model's native offset from the center at an owner age.
    fn position(&self, age: u32) -> IVec3 {
        let steps = age.clamp(MARCH.0 - 1, MARCH.1) - (MARCH.0 - 1);
        self.spawn + self.step * steps as i32
    }
}

impl EffectBehavior for ToySoldier {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            let source = context
                .source
                .as_ref()
                .context("toy soldier requires the source pose")?;
            // The center lies on the ground.
            let center = native(context.origin);
            let acting = native(source.position) - center;
            // The heading a = atan2(dx, dz) from the center to the source truncates to
            // native turn units; with b = 0x800 - a the spawn point is
            // (x - 330 sin b, 0, z + 330 cos b) and the step is (-45 sin b, 0, 45 cos b).
            let heading = Angle::units_from_radians((acting.x as f32).atan2(acting.z as f32));
            let a = heading as i32;
            let b = 0x800 - a;
            self.spawn = IVec3::new(
                acting.x - TRIG.sin(Angle(b)).mul(330),
                -center.y,
                acting.z + TRIG.cos(Angle(b)).mul(330),
            );
            self.step = IVec3::new(-TRIG.sin(Angle(b)).mul(45), 0, TRIG.cos(Angle(b)).mul(45));
            self.yaw = a;
        }
        let mut effect = context.branch(None, 0);
        if age == 0 {
            effect.start(EffectOperation::CaptureFrame(FrameRecipe {
                slot: FrameSlot(CENTER),
                origin: EffectAnchor::INVOCATION,
                axes: Vec3::ONE,
                heading: FrameHeading::Direction(Vec3::Z),
                offset: Vec3::ZERO,
                reach: None,
                floor: false,
            }))?;
        }
        if age == MODEL_AGE {
            let rotation = euler_yxz(IVec3::new(0, self.yaw, 0));
            let poses: Vec<Transform> = (MODEL_AGE..=MARCH.1)
                .map(|owner| Transform {
                    translation: world(self.position(owner)),
                    rotation,
                    scale: Vec3::ONE,
                })
                .collect();
            effect.start(EffectOperation::Model(ModelRecipe {
                asset: ModelAssetId(0),
                slot: ModelSlot(0),
                ticks: MODEL_TICKS,
                anchor: EffectAnchor::frame(CENTER, Vec3::ZERO),
                vanish: 14,
                poses: Cow::Owned(poses),
                ..ModelRecipe::DEFAULT
            }))?;
        }
        if matches!(age, 28 | 33 | 38) {
            effect.start(EffectOperation::sound(SoundRecipe::at(
                0xcc,
                EffectAnchor::frame(CENTER, world(self.position(age))),
            )))?;
        }
        if age == BURST_AGE {
            effect.start(EffectOperation::sound(SoundRecipe::at(
                0x1c6,
                EffectAnchor::frame(CENTER, world(self.position(age))),
            )))?;
            self.flashes = select_flashes(context);
        }
        if let Some(local) = age.checked_sub(BURST_AGE) {
            let rotation = euler_yxz(IVec3::new(0, self.yaw, 0));
            let origin = world(self.position(BURST_AGE));
            let mut effect = context.branch(None, 0);
            for (start, cell, flash, draws) in &self.flashes {
                if *start != local {
                    continue;
                }
                let x = CELLS.get(*cell).cloned().unwrap_or_default();
                // The model's axes scale cell offsets by 4; the flash quad keeps its size.
                let offset = rotation * world(IVec3::new(x, -50, -110) * 4);
                effect.start(EffectOperation::Sprite(SpriteRecipe {
                    assets: SpriteChoice::Fixed(SpriteAssetId(*flash)),
                    palettes: SpriteChoice::Fixed(FLASH_PALETTE),
                    playback: SpritePlayback::Hold {
                        frame: SpriteChoice::Fixed(0),
                        ticks: *draws,
                    },
                    anchor: EffectAnchor::frame(CENTER, origin + offset).unshifted(),
                    ..SpriteRecipe::DEFAULT
                }))?;
            }
        }
        if age == REVEAL_AGE {
            for recipient in 0..context.recipients {
                // Hit mark code 0x29 or 0x129; bit 0x100 mirrors it.
                let mirror = context.random.random_bool(0.5);
                context
                    .branch(Some(recipient), 0)
                    .start(EffectOperation::ActorVisual(ActorVisual::Impact {
                        visual: 0x29,
                        scale: 1.0,
                        anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                        mirror,
                    }))?;
            }
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age >= LAST_AGE))
    }
}

/// Chooses the flash of each cell and returns `(burst age of the first draw, cell, flash, draws)`.
///
/// A waiting cell selects on burst age `s` when a random bit is set or `s > 2`
/// and draws on ages `s + 1` and `s + 2` that are at most 4.
fn select_flashes(context: &mut EffectContext) -> Vec<(u32, usize, usize, u16)> {
    let mut flashes = Vec::new();
    for cell in 0..CELLS.len() {
        for selection in 0..BURST_AGES {
            if context.random.random_bool(0.5) || selection > 2 {
                let flash = context.random.random_range(0..6);
                let first = selection + 1;
                let draws = (BURST_AGES - first).min(2) as u16;
                if draws > 0 {
                    flashes.push((first, cell, flash, draws));
                }
                break;
            }
        }
    }
    flashes
}
