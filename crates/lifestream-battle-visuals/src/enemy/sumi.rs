//! Defines SUMI's ink stream from the acting enemy to each recipient.
//!
//! Smog, Erupt and Evil Poison play this effect. [`Sumi`] runs a branch for
//! each result recipient, starting four ticks apart. Each branch sends pairs of
//! ink blobs to the recipient and plays a pulsing burst there that throws
//! splashes outward.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Saves the world-aligned frame at the source point. |
//! | 0..=2, 4..=6, 8..=10 | Starts two ink blobs that move toward the recipient for 12 ticks; the second trails by half a step. |
//! | 12 | Saves the recipient point again, reveals the recipient's result and starts the burst. |
//! | 12..=41 | Draws the burst center with a pulsing scale and throws a splash each tick. |
//! | 42 | Ends the branch; the root returns after the last branch ends. |
//!
//! The blobs start at the acting enemy's attachment selector 9 and move by the
//! native step `v = trunc((target - source) / 12)` per axis after each draw. The
//! second blob of a pair starts at `source - trunc(v / 2)`.
//!
//! Half of the splash choices select tables that the game data does not ship,
//! so those splashes draw nothing.

use super::frames::continued;
use crate::native::{native_vec, world_vec};
use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::{
    asset::{EffectAsset, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{Branch, EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorSlot, EffectAnchor, EffectOperation, FrameHeading, FrameRecipe, FrameSlot,
        ParticleDistribution, ParticleRecipe, PointSelection, SoundRecipe, SpriteAssetId,
        SpriteChoice, SpritePlayback, SpriteRecipe, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::f32::consts::TAU;

/// Binds a sprite bank to its table, texture, palette row and group count.
struct Bank {
    /// Script-local bank identity.
    asset: SpriteAssetId,
    /// VFS sprite table path.
    table: &'static str,
    /// VFS texture path of the table's source page.
    texture: &'static str,
    /// Zero-based palette row: the table's packed palette `>> 6` minus the texture's palette origin 480.
    palette: u8,
    /// Number of groups displayed in order.
    groups: usize,
}

/// Selects the ink blob bank; packed palette rows 480 give row 0.
const INK: Bank = Bank {
    asset: SpriteAssetId(0),
    table: "ff7/data/battle/sumi.s",
    texture: "ff7/data/battle/sumi_a00.tex",
    palette: 0,
    groups: 1,
};
/// Selects the burst center bank; rows 481 give row 1.
const CENTER: Bank = Bank {
    asset: SpriteAssetId(1),
    table: "ff7/data/battle/special/sumi/hit1.s",
    texture: "ff7/data/battle/sumi_a00.tex",
    palette: 1,
    groups: 1,
};
/// Selects the first splash bank; rows 482 give row 2.
const SPLASH_A: Bank = Bank {
    asset: SpriteAssetId(2),
    table: "ff7/data/battle/special/sumi/hit21.s",
    texture: "ff7/data/battle/sumi_a01.tex",
    palette: 2,
    groups: 8,
};
/// Selects the second splash bank; rows 482 give row 2.
const SPLASH_B: Bank = Bank {
    asset: SpriteAssetId(3),
    table: "ff7/data/battle/special/sumi/hit22.s",
    texture: "ff7/data/battle/sumi_a01.tex",
    palette: 2,
    groups: 8,
};

/// Declares a bank's sprite table.
const fn sprite(bank: &Bank) -> EffectAsset {
    EffectAsset::Sprite(SpriteSource {
        palette: bank.palette,
        ..SpriteSource::new(
            bank.asset.0,
            bank.table,
            SpriteTextures::Single(bank.texture),
            SpriteFrames::Range {
                start: 0,
                end: bank.groups,
            },
            EffectBlend::Additive,
        )
    })
}

/// Declares SUMI's sprite banks and its dispatch entry.
pub(crate) static SUMI: EffectScript = EffectScript {
    name: "sumi",
    assets: &[
        sprite(&INK),
        sprite(&CENTER),
        sprite(&SPLASH_A),
        sprite(&SPLASH_B),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Plays recipient-spaced ink streams, bursts and result reveals.
#[derive(Clone)]
struct Sumi {
    /// Native ink step per tick of each started branch, keyed by recipient index.
    steps: Vec<(usize, Vec3)>,
}

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: Sumi = Sumi { steps: Vec::new() };

/// Starts [recipient branches](crate#recipient-branches) four ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);

/// Lists the branch ages that start an ink blob pair.
const INK_BIRTHS: [u32; 9] = [0, 1, 2, 4, 5, 6, 8, 9, 10];

/// Defines the number of steps an ink blob takes to the recipient.
const INK_STEPS: u32 = 12;

/// Lists the native Q12 ink blob scales by phase index.
const INK_SCALES: [f32; 6] = [4096.0, 6144.0, 5120.0, 4352.0, 2432.0, 1536.0];

/// Defines the branch age that starts the burst.
const BURST_AGE: u32 = 12;

/// Defines the burst's duration in battle frames.
const BURST_TICKS: u32 = 30;

/// Defines the [recipient branch](crate#recipient-branches) length in ticks.
const BRANCH_TICKS: u32 = BURST_AGE + BURST_TICKS;

/// Selects the saved burst center slot.
const BURST: usize = 2;

/// Identifies the world-aligned frame at the ink source point.
const SOURCE_FRAME: usize = 0;

/// Defines a splash thrown by the burst.
struct Splash {
    /// Bank of the splash; absent for the choices without shipped tables.
    bank: Option<&'static Bank>,
    /// Splash offset from the burst center in Bevy world units.
    offset: Vec3,
    /// Dimensionless splash scale.
    scale: f32,
}

impl EffectBehavior for Sumi {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe::at(
                    0x8a,
                    EffectAnchor::source(PointSelection::Attachment(9)),
                )))?;
        }
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            let splash = age
                .checked_sub(BURST_AGE)
                .filter(|burst| *burst < BURST_TICKS)
                .map(|burst| splash(burst, context));
            if age == 0 {
                let source = context
                    .source
                    .as_ref()
                    .and_then(|source| source.attachments.get(9).cloned().flatten());
                let target = context
                    .recipient_points
                    .get(recipient)
                    .and_then(|point| point.as_ref())
                    .map(|point| point.position);
                if let Some((source, target)) = source.zip(target) {
                    // Division truncates per axis.
                    let difference = native_vec(target - source);
                    self.steps
                        .push((recipient, (difference / INK_STEPS as f32).trunc()));
                }
            }
            let step = self
                .steps
                .iter()
                .find(|(owner, _)| *owner == recipient)
                .map(|(_, step)| *step);
            let mut branch = context.branch(Some(recipient), 0);
            if age == 0 {
                // The source uses the actor's tenth selector; a Z heading keeps world axes.
                branch.start(EffectOperation::CaptureFrame(FrameRecipe {
                    slot: FrameSlot(SOURCE_FRAME),
                    origin: EffectAnchor::source(PointSelection::Attachment(9)).unshifted(),
                    axes: Vec3::ONE,
                    heading: FrameHeading::Direction(Vec3::Z),
                    offset: Vec3::ZERO,
                    reach: None,
                    floor: false,
                }))?;
            }
            if let Some(step) = step {
                ink(&mut branch, age, &step)?;
            }
            if age == BURST_AGE {
                branch.start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(BURST),
                    anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                })?;
                branch.start(EffectOperation::RevealRecipient)?;
            }
            if let Some(splash) = splash {
                burst(&mut branch, age - BURST_AGE, &splash)?;
            }
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)?,
        ))
    }
}

/// Draws every live ink blob at branch `age` for a tick.
///
/// `step` is the native step per tick. A blob born at age `b` sits at
/// `(age - b) * step` from the source; the trailing blob of a pair sits a
/// further `trunc(step / 2)` back.
fn ink(branch: &mut Branch<'_>, age: u32, step: &Vec3) -> Result<()> {
    for birth in INK_BIRTHS {
        let Some(moves) = age.checked_sub(birth).filter(|moves| *moves < INK_STEPS) else {
            continue;
        };
        for trail in 0..2_u32 {
            let phase = (2 * (birth % 4) + trail) as usize;
            let Some(scale) = INK_SCALES.get(phase) else {
                continue;
            };
            let native = *step * moves as f32 - (*step / 2.0).trunc() * trail as f32;
            // Each blob continues its draw of the previous tick.
            let key = (2 * birth + trail) as u16;
            branch.start(continued(
                EffectOperation::Sprite(SpriteRecipe {
                    anchor: EffectAnchor::frame(SOURCE_FRAME, world_vec(native)).unshifted(),
                    playback: SpritePlayback::Hold {
                        frame: SpriteChoice::Fixed(0),
                        ticks: 1,
                    },
                    // The native scale is 6 * phase_scale / 4 in Q12.
                    scale: SpriteScale::uniform(6.0 * scale / 4.0 / 4096.0),
                    assets: SpriteChoice::Fixed(INK.asset),
                    palettes: SpriteChoice::Fixed(INK.palette),
                    ..SpriteRecipe::DEFAULT
                }),
                key,
            ))?;
        }
    }
    Ok(())
}

/// Returns the native burst radius `(sin(burst * 0x44) * 40) >> 12` at burst age `burst`.
fn radius(burst: u32) -> i32 {
    let sine = Q12::from_f32_round((burst as f32 * 68.0 * Angle::RADIANS_PER_UNIT).sin()).0;
    Q12(sine).mul(40)
}

/// Draws the splash thrown at burst age `burst` in `0..30`.
fn splash(burst: u32, context: &mut EffectContext) -> Splash {
    let radius = radius(burst);
    // The radius grows by four through age 9 and shrinks by one afterward.
    let adjusted = if burst < 10 { radius + 4 } else { radius - 1 };
    let angle = context.random.random_range(0.0..TAU);
    let turn = context.random.random_range(0.0..TAU);
    let bank = match context.random.random_range(0..4) {
        0 => Some(&SPLASH_A),
        1 => Some(&SPLASH_B),
        _ => None,
    };
    // Native local (cos, sin, 0) * 10r turns about Y; Bevy negates Y and Z at 0.01 per unit.
    let local = Vec3::new(angle.cos(), -angle.sin(), 0.0) * 10.0 * adjusted as f32 * BATTLE_SCALE;
    Splash {
        bank,
        offset: Quat::from_rotation_y(turn) * local,
        // Native Q12 scale 200r'.
        scale: 200.0 * Q12(adjusted).to_f32(),
    }
}

/// Draws the burst center and throws `splash` at burst age `burst`.
fn burst(branch: &mut Branch<'_>, burst: u32, splash: &Splash) -> Result<()> {
    let radius = radius(burst);
    if radius > 0 {
        branch.start(EffectOperation::Sprite(SpriteRecipe {
            anchor: EffectAnchor::saved(BURST),
            playback: SpritePlayback::Hold {
                frame: SpriteChoice::Fixed(0),
                ticks: 1,
            },
            // Native Q12 scale 400r.
            scale: SpriteScale::uniform(400.0 * Q12(radius).to_f32()),
            assets: SpriteChoice::Fixed(CENTER.asset),
            palettes: SpriteChoice::Fixed(CENTER.palette),
            ..SpriteRecipe::DEFAULT
        }))?;
    }
    let Some(bank) = splash.bank else {
        return Ok(());
    };
    branch.start(EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::saved(BURST),
            scale: SpriteScale::uniform(splash.scale),
            assets: SpriteChoice::Fixed(bank.asset),
            palettes: SpriteChoice::Fixed(bank.palette),
            ..SpriteRecipe::DEFAULT
        },
        count: 1,
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed {
                value: splash.offset,
            },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        ..ParticleRecipe::DEFAULT
    }))
}
