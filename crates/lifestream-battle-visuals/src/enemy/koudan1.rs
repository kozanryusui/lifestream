//! Defines KOUDAN1's light shell from the acting enemy to each recipient.
//!
//! Light Shell, Pyramid, Capsule and Reanimagic play this effect. [`Koudan1`]
//! runs a branch for each result recipient, starting four ticks apart. Each
//! branch flies a glowing shell to the recipient, flashes a growing light disc
//! there and scatters sparkles around it.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Saves the world origin frame. |
//! | 0..=19 | Draws the shell, then moves it by the native step `trunc((target - source) / 20)`. |
//! | 19..=27 | Spawns three sparkles near the live recipient point each tick. |
//! | 20 | Reveals the recipient's result and flashes the light disc at the live recipient point. |
//! | 40 | Ends the branch; the root returns after the last branch ends. |
//!
//! # Shell placements
//!
//! The shell starts at the acting enemy's attachment selector 8. It draws
//! eleven placements each tick. Placement `i` sits at the native position
//! `trunc(shell * (6 - i) / 6)` per axis about the world origin, so the
//! placements spread from the shell through the arena center and beyond it.

use super::frames::continued;
use crate::native::{native_vec, world_vec};
use lifestream_battle::authoring::color;

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{Branch, EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        EffectAnchor, EffectOperation, FrameHeading, FrameRecipe, FrameSlot, MeshAnimation,
        MeshAssetId, MeshMotion, MeshRecipe, MeshSample, ParticleDistribution, ParticleRecipe,
        PointSelection, SoundRecipe, SpriteAssetId, SpriteChoice, SpritePlayback, SpriteRecipe,
        SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::Result;
use bevy::prelude::*;
use std::f32::consts::TAU;

/// Binds a sprite bank to its table, texture and palette row.
pub(super) struct Bank {
    /// Script-local bank identity.
    pub(super) asset: SpriteAssetId,
    /// VFS sprite table path.
    table: &'static str,
    /// VFS texture path of the table's source page.
    texture: &'static str,
    /// Zero-based palette row: the table's packed palette `>> 6` minus the texture's palette origin 480.
    pub(super) palette: u8,
}

/// Defines the VFS path of the round glow texture.
const ROUND: &str = "ff7/data/battle/special/koudan1/koudan00.tex";
/// Defines the VFS path of the ring texture.
const RING: &str = "ff7/data/battle/special/koudan1/koudan01.tex";
/// Defines the VFS path of the sparkle texture.
const SPARKLE: &str = "ff7/data/battle/special/koudan1/koudan02.tex";
/// Defines the VFS path of the star texture.
const STAR: &str = "ff7/data/battle/special/koudan1/koudan03.tex";

/// Builds a bank from its identity, table, texture and palette row.
pub(super) const fn bank(
    asset: usize,
    table: &'static str,
    texture: &'static str,
    palette: u8,
) -> Bank {
    Bank {
        asset: SpriteAssetId(asset),
        table,
        texture,
        palette,
    }
}

/// Lists the shell banks for each placement in drawing order.
///
/// Placement one draws the star, ring and haze banks; the others draw a glow bank.
const SHELL: [&[Bank]; 11] = [
    &[bank(0, "ff7/data/battle/special/koudan1/maru1.s", ROUND, 0)],
    &[
        bank(1, "ff7/data/battle/special/koudan1/hosi1.s", STAR, 13),
        bank(2, "ff7/data/battle/special/koudan1/wa1.s", RING, 10),
        bank(3, "ff7/data/battle/special/koudan1/bokasi.s", RING, 12),
    ],
    &[bank(4, "ff7/data/battle/special/koudan1/maru2.s", ROUND, 1)],
    &[bank(5, "ff7/data/battle/special/koudan1/maru3.s", ROUND, 2)],
    &[bank(6, "ff7/data/battle/special/koudan1/maru4.s", ROUND, 3)],
    &[bank(7, "ff7/data/battle/special/koudan1/maru5.s", ROUND, 4)],
    &[bank(8, "ff7/data/battle/special/koudan1/maru6.s", ROUND, 5)],
    &[bank(9, "ff7/data/battle/special/koudan1/maru7.s", ROUND, 6)],
    &[bank(
        10,
        "ff7/data/battle/special/koudan1/maru8.s",
        ROUND,
        7,
    )],
    &[bank(
        11,
        "ff7/data/battle/special/koudan1/maru9.s",
        ROUND,
        8,
    )],
    &[bank(
        12,
        "ff7/data/battle/special/koudan1/maru10.s",
        ROUND,
        9,
    )],
];

/// Lists the sparkle banks; packed palette rows 494..=496 give rows 14..=16.
const SPARKLES: [Bank; 3] = [
    bank(13, "ff7/data/battle/special/koudan1/hikari1.s", SPARKLE, 14),
    bank(14, "ff7/data/battle/special/koudan1/hikari2.s", SPARKLE, 15),
    bank(15, "ff7/data/battle/special/koudan1/hikari3.s", SPARKLE, 16),
];

/// Declares a bank's sprite table with `groups` groups in order.
pub(super) const fn sprite(bank: &Bank, groups: usize) -> EffectAsset {
    EffectAsset::Sprite(SpriteSource {
        palette: bank.palette,
        ..SpriteSource::new(
            bank.asset.0,
            bank.table,
            SpriteTextures::Single(bank.texture),
            SpriteFrames::Range {
                start: 0,
                end: groups,
            },
            EffectBlend::Additive,
        )
    })
}

/// Declares KOUDAN1's light disc, sprite banks and its dispatch entry.
pub(crate) static KOUDAN1: EffectScript = EffectScript {
    name: "koudan1",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            // Native descriptor multiplier 25 precedes world-unit conversion.
            scale: 25.0,
            ..MeshSource::new(
                0,
                "ff7/data/battle/special/koudan1/hikari.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        sprite(&SHELL[0][0], 1),
        sprite(&SHELL[1][0], 1),
        sprite(&SHELL[1][1], 1),
        sprite(&SHELL[1][2], 1),
        sprite(&SHELL[2][0], 1),
        sprite(&SHELL[3][0], 1),
        sprite(&SHELL[4][0], 1),
        sprite(&SHELL[5][0], 1),
        sprite(&SHELL[6][0], 1),
        sprite(&SHELL[7][0], 1),
        sprite(&SHELL[8][0], 1),
        sprite(&SHELL[9][0], 1),
        sprite(&SHELL[10][0], 1),
        sprite(&SPARKLES[0], 6),
        sprite(&SPARKLES[1], 6),
        sprite(&SPARKLES[2], 6),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Plays recipient-spaced light shells, flashes and result reveals.
#[derive(Clone)]
struct Koudan1 {
    /// Native start point and step per tick of each started branch's shell, keyed by recipient index.
    flights: Vec<(usize, Vec3, Vec3)>,
}

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: Koudan1 = Koudan1 {
    flights: Vec::new(),
};

/// Starts [recipient branches](crate#recipient-branches) four ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);

/// Defines the number of shell flight steps.
const STEPS: u32 = 20;

/// Defines the [recipient branch](crate#recipient-branches) length in ticks.
const BRANCH_TICKS: u32 = 40;

/// Defines the light disc's display duration in battle frames.
pub(super) const DISC_TICKS: u16 = 15;

/// Selects the frame whose origin is the world origin.
pub(super) const ORIGIN_FRAME: usize = 0;

/// Defines the light disc sample at disc age `age`.
///
/// Native Euler X `-0x400` turns the flat disc to face the camera; Q12 scale is
/// `0x1000 + 800 * age` and the inverse control word `age * 0x100` keeps
/// `255 - 16 * age` of 255 of the colors.
pub(super) fn disc(age: u16) -> MeshSample {
    MeshSample {
        transform: Transform {
            rotation: Quat::from_rotation_x(-TAU / 4.0),
            scale: Vec3::splat((4096.0 + 800.0 * f32::from(age)) / 4096.0),
            ..Transform::IDENTITY
        },
        display_mix: color::keep(color::inverse_level(i32::from(age) * 0x100)),
        ..MeshSample::IDENTITY
    }
}

impl EffectBehavior for Koudan1 {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe::at(
                    0x188,
                    EffectAnchor::source(PointSelection::Attachment(8)),
                )))?;
        }
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            if age == 0 {
                let source = context
                    .source
                    .as_ref()
                    .and_then(|source| source.attachments.get(8).cloned().flatten());
                let target = context
                    .recipient_points
                    .get(recipient)
                    .and_then(|point| point.as_ref())
                    .map(|point| point.position);
                if let Some((source, target)) = source.zip(target) {
                    let (source, target) = (native_vec(source), native_vec(target));
                    let step = ((target - source) / STEPS as f32).trunc();
                    self.flights.push((recipient, source, step));
                }
            }
            let flight = self
                .flights
                .iter()
                .find(|(owner, _, _)| *owner == recipient)
                .map(|(_, source, step)| (*source, *step));
            let mut branch = context.branch(Some(recipient), 0);
            if age == 0 {
                // A zero projection mask places the frame at the world origin.
                branch.start(EffectOperation::CaptureFrame(FrameRecipe {
                    slot: FrameSlot(ORIGIN_FRAME),
                    origin: EffectAnchor::source(PointSelection::Attachment(8)),
                    axes: Vec3::ZERO,
                    heading: FrameHeading::Direction(Vec3::Z),
                    offset: Vec3::ZERO,
                    reach: None,
                    floor: false,
                }))?;
            }
            if let Some((source, step)) = flight.filter(|_| age < STEPS) {
                shell(&mut branch, &SHELL, source + step * age as f32, age, 0)?;
            }
            if (19..28).contains(&age) {
                for sparkle in &SPARKLES {
                    branch.start(EffectOperation::ParticleBurst(ParticleRecipe {
                        sprite: SpriteRecipe {
                            anchor: EffectAnchor::recipient(PointSelection::Attachment(0))
                                .unshifted(),
                            // Native Q12 scale 0x2000 is 2.0.
                            scale: SpriteScale::uniform(2.0),
                            assets: SpriteChoice::Fixed(sparkle.asset),
                            palettes: SpriteChoice::Fixed(sparkle.palette),
                            ..SpriteRecipe::DEFAULT
                        },
                        count: 1,
                        distribution: ParticleDistribution::Independent {
                            // Native offsets [-800, 799] per axis become world units at 0.01, with Y and Z negated.
                            position: VectorSpread::BoxRange {
                                min: Vec3::new(-8.0, -7.99, -7.99),
                                max: Vec3::new(7.99, 8.0, 8.0),
                            },
                            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
                        },
                        ..ParticleRecipe::DEFAULT
                    }))?;
                }
            }
            if age == STEPS {
                branch.start(EffectOperation::RevealRecipient)?;
                branch.start(EffectOperation::sound(SoundRecipe::at(
                    0x189,
                    EffectAnchor::recipient(PointSelection::Attachment(0)),
                )))?;
                branch.start(EffectOperation::Mesh(MeshRecipe {
                    anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                    motion: Some(MeshMotion::Camera),
                    mesh: MeshAssetId(0),
                    animation: MeshAnimation::Samples((0..DISC_TICKS).map(disc).collect()),
                    ..MeshRecipe::DEFAULT
                }))?;
            }
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)?,
        ))
    }
}

/// Draws the shell's eleven placements of `placements` for a tick at native absolute position `point` of flight step `age`.
///
/// The star of placement one pulses with `age`. The draws continue the
/// previous tick's draws of continuity keys `key..key + 44` in the branch, so
/// shells that fly at the same time in a branch need keys 44 apart.
pub(super) fn shell(
    branch: &mut Branch<'_>,
    placements: &[&[Bank]; 11],
    point: Vec3,
    age: u32,
    key: u16,
) -> Result<()> {
    for (placement, banks) in placements.iter().enumerate() {
        // The native placement is trunc(point * (6 - i) / 6) per axis.
        let scaled = (point * (6.0 - placement as f32) / 6.0).trunc();
        let anchor = EffectAnchor::frame(ORIGIN_FRAME, world_vec(scaled)).unshifted();
        for (index, bank) in banks.iter().enumerate() {
            // The star pulses with native Q12 scale 0x2000 + (sin(age * 0x400) >> 1).
            let scale = if placement == 1 && index == 0 {
                (8192.0 + 2048.0 * (age as f32 * TAU / 4.0).sin()) / 4096.0
            } else {
                1.0
            };
            let key = key + 4 * placement as u16 + index as u16;
            branch.start(continued(
                EffectOperation::Sprite(SpriteRecipe {
                    anchor: anchor.clone(),
                    playback: SpritePlayback::Hold {
                        frame: SpriteChoice::Fixed(0),
                        ticks: 1,
                    },
                    scale: SpriteScale::uniform(scale),
                    assets: SpriteChoice::Fixed(bank.asset),
                    palettes: SpriteChoice::Fixed(bank.palette),
                    ..SpriteRecipe::DEFAULT
                }),
                key,
            ))?;
        }
    }
    Ok(())
}
