//! Defines KOUDAN2's light shells, drifting sparkles and flash at each recipient.
//!
//! Four Laser and Rider Breath play this effect. [`Koudan2`] runs a branch for
//! each result recipient, starting four ticks apart. Each branch fires three
//! glowing shells from the acting enemy, scatters drifting sparkles and glows
//! around the recipient and flashes a growing light disc there. The arena
//! darkens while the branches run.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Saves the world origin frame and requests the arena darkening. |
//! | 0, 3, 6 | Starts a shell; each shell draws fifteen ticks, then moves by the native step `trunc((target - source) / 15)`. |
//! | 19..=37 | Starts three sparkles near the live recipient point each tick. |
//! | 19..=27 | Starts three glows near the live recipient point each tick. |
//! | 20 | Reveals the recipient's result. |
//! | 25 | Flashes the light disc at the recipient point of this tick and plays sound `0x189`. |
//! | 40 | Requests the arena brightening. |
//! | 50 | Ends the branch; the root returns after the last branch ends. |
//!
//! The root plays sound `0x188` at the acting enemy on age 0. The shell
//! placements and the light disc match [`super::KOUDAN1`].
//!
//! # Sparkles and glows
//!
//! Each sparkle and glow starts at the live recipient point plus a native
//! offset in `[-800, 799]` per axis. Its native velocity per battle frame is
//! `(cos(a) * r >> 12, sin(a) * r >> 12, 0)` turned about native Y by a second
//! random angle, with radius `r` 120 for sparkles and 60 for glows. Each tick
//! draws the sprite first and moves it afterward.
//!
//! - A sparkle draws a random bank of three at Q12 scale `0x2000` and shows
//!   source group `age`; it ends after the bank's six groups.
//! - A glow draws a random group of seven. Its Q12 scale starts at
//!   `0x1000`, `0x1800` or `0x2000` and rises by `0x180` after each draw. Its
//!   RGB is `sin(age * 0x80) * 80 >> 12` of the neutral 128. It ends after
//!   sixteen draws.
//!
//! # Arena darkening
//!
//! Each branch requests a stage fade to Q12 `0x1000` on its age 0 and back to
//! zero on its age 40, each over ten ticks. A request starts a fade only when
//! no fade runs.
//!
//! # Differences
//!
//! - (a) Random angles turn the velocity with integer Q12 sine and cosine
//!   values; the rounding of the original's matrix product is not reproduced.

use super::{
    fade::{stage_fade, FadeRequest},
    koudan1::{self, Bank, ORIGIN_FRAME},
};
use crate::native::{native, native_vec, world};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{Branch, EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        ArenaFadeRecipe, ArenaTarget, EffectAnchor, EffectOperation, FrameHeading, FrameRecipe,
        FrameSlot, MeshAnimation, MeshAssetId, MeshMotion, MeshRecipe, ParticleDistribution,
        ParticleRecipe, PointSelection, SoundRecipe, SpriteAssetId, SpriteChoice, SpriteColor,
        SpritePlayback, SpriteRecipe, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::borrow::Cow;

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F64RoundMasked;

/// Defines the VFS path of the round glow texture.
const ROUND: &str = "ff7/data/battle/special/koudan2/koudan00.tex";
/// Defines the VFS path of the ring texture.
const RING: &str = "ff7/data/battle/special/koudan2/koudan01.tex";
/// Defines the VFS path of the sparkle and glow texture.
const SPARKLE: &str = "ff7/data/battle/special/koudan2/koudan02.tex";
/// Defines the VFS path of the star texture.
const STAR: &str = "ff7/data/battle/special/koudan2/koudan03.tex";

/// Lists the shell banks for each placement in drawing order.
///
/// Placement one draws the star, ring and haze banks; the others draw a glow
/// bank. Packed palette rows 480..=493 give rows 0..=13.
const SHELL: [&[Bank]; 11] = [
    &[koudan1::bank(
        0,
        "ff7/data/battle/special/koudan2/maru1.s",
        ROUND,
        0,
    )],
    &[
        koudan1::bank(1, "ff7/data/battle/special/koudan2/hosi1.s", STAR, 13),
        koudan1::bank(2, "ff7/data/battle/special/koudan2/wa1.s", RING, 10),
        koudan1::bank(3, "ff7/data/battle/special/koudan2/bokasi.s", RING, 12),
    ],
    &[koudan1::bank(
        4,
        "ff7/data/battle/special/koudan2/maru2.s",
        ROUND,
        1,
    )],
    &[koudan1::bank(
        5,
        "ff7/data/battle/special/koudan2/maru3.s",
        ROUND,
        2,
    )],
    &[koudan1::bank(
        6,
        "ff7/data/battle/special/koudan2/maru4.s",
        ROUND,
        3,
    )],
    &[koudan1::bank(
        7,
        "ff7/data/battle/special/koudan2/maru5.s",
        ROUND,
        4,
    )],
    &[koudan1::bank(
        8,
        "ff7/data/battle/special/koudan2/maru6.s",
        ROUND,
        5,
    )],
    &[koudan1::bank(
        9,
        "ff7/data/battle/special/koudan2/maru7.s",
        ROUND,
        6,
    )],
    &[koudan1::bank(
        10,
        "ff7/data/battle/special/koudan2/maru8.s",
        ROUND,
        7,
    )],
    &[koudan1::bank(
        11,
        "ff7/data/battle/special/koudan2/maru9.s",
        ROUND,
        8,
    )],
    &[koudan1::bank(
        12,
        "ff7/data/battle/special/koudan2/maru10.s",
        ROUND,
        9,
    )],
];

/// Lists the sparkle banks; packed palette rows 494..=496 give rows 14..=16.
const SPARKLES: [Bank; 3] = [
    koudan1::bank(13, "ff7/data/battle/special/koudan2/hikari1.s", SPARKLE, 14),
    koudan1::bank(14, "ff7/data/battle/special/koudan2/hikari2.s", SPARKLE, 15),
    koudan1::bank(15, "ff7/data/battle/special/koudan2/hikari3.s", SPARKLE, 16),
];

/// Defines the VFS path of the glow sprite table.
const GLOW_TABLE: &str = "ff7/data/battle/special/koudan2/kou1.s";

/// Defines the bank identity of the first glow group; group `g` uses bank `GLOW + g`.
const GLOW: usize = 16;

/// Declares a glow bank for source group `group`.
///
/// Each group of the glow table names its own packed palette row `497 + group`,
/// which gives row `17 + group`.
const fn glow(group: usize) -> EffectAsset {
    EffectAsset::Sprite(SpriteSource {
        palette: 17 + group as u8,
        ..SpriteSource::new(
            GLOW + group,
            GLOW_TABLE,
            SpriteTextures::Single(SPARKLE),
            SpriteFrames::Range {
                start: group,
                end: group + 1,
            },
            EffectBlend::Additive,
        )
    })
}

/// Declares KOUDAN2's light disc, sprite banks and its dispatch entry.
pub(crate) static KOUDAN2: EffectScript = EffectScript {
    name: "koudan2",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            // Native descriptor multiplier 25 precedes world-unit conversion.
            scale: 25.0,
            ..MeshSource::new(
                0,
                "ff7/data/battle/special/koudan2/hikari.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        koudan1::sprite(&SHELL[0][0], 1),
        koudan1::sprite(&SHELL[1][0], 1),
        koudan1::sprite(&SHELL[1][1], 1),
        koudan1::sprite(&SHELL[1][2], 1),
        koudan1::sprite(&SHELL[2][0], 1),
        koudan1::sprite(&SHELL[3][0], 1),
        koudan1::sprite(&SHELL[4][0], 1),
        koudan1::sprite(&SHELL[5][0], 1),
        koudan1::sprite(&SHELL[6][0], 1),
        koudan1::sprite(&SHELL[7][0], 1),
        koudan1::sprite(&SHELL[8][0], 1),
        koudan1::sprite(&SHELL[9][0], 1),
        koudan1::sprite(&SHELL[10][0], 1),
        koudan1::sprite(&SPARKLES[0], SPARKLE_GROUPS as usize),
        koudan1::sprite(&SPARKLES[1], SPARKLE_GROUPS as usize),
        koudan1::sprite(&SPARKLES[2], SPARKLE_GROUPS as usize),
        glow(0),
        glow(1),
        glow(2),
        glow(3),
        glow(4),
        glow(5),
        glow(6),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Starts [recipient branches](crate#recipient-branches) four ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);

/// Defines the number of drawn shell ticks.
const STEPS: u32 = 15;

/// Defines the [recipient branch](crate#recipient-branches) length in ticks.
const BRANCH_TICKS: u32 = 50;

/// Defines the branch age that requests the arena brightening.
const BRIGHTEN: u32 = 40;

/// Defines the stage fade duration in battle frames.
const FADE_TICKS: i64 = 10;

/// Defines the group count of each sparkle bank.
const SPARKLE_GROUPS: u32 = 6;

/// Defines the number of glow draws.
const GLOW_TICKS: u32 = 16;

/// Holds a drifting sparkle or glow in native units.
#[derive(Clone)]
struct Mote {
    /// Native absolute position.
    point: IVec3,
    /// Native displacement per battle frame.
    velocity: IVec3,
    /// Bank identity of the drawn sprite.
    bank: usize,
    /// Native Q12 scale.
    scale: i32,
    /// Number of finished draws.
    age: u32,
}

/// Holds a recipient branch's captured flight and its live sprites.
#[derive(Clone)]
struct Lane {
    /// Native start point and step per tick of the shells, absent without source or recipient points.
    flight: Option<(Vec3, Vec3)>,
    /// Live sparkles.
    sparkles: Vec<Mote>,
    /// Live glows.
    glows: Vec<Mote>,
}

/// Plays recipient-spaced light shells, sparkles, flashes and result reveals.
#[derive(Clone)]
struct Koudan2 {
    /// Branch state by recipient index, filled on root age 0.
    lanes: Vec<Lane>,
}

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: Koudan2 = Koudan2 { lanes: Vec::new() };

impl EffectBehavior for Koudan2 {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            self.lanes = vec![
                Lane {
                    flight: None,
                    sparkles: Vec::new(),
                    glows: Vec::new(),
                };
                context.recipients
            ];
            let requests: Vec<FadeRequest> = (0..context.recipients as u32)
                .flat_map(|branch| {
                    [(0, 0x1000), (BRIGHTEN, 0)].map(|(age, target)| FadeRequest {
                        age: 4 * branch + age,
                        target,
                        ticks: FADE_TICKS,
                    })
                })
                .collect();
            let samples = stage_fade(&requests);
            let mut root = context.branch(None, 0);
            root.start(EffectOperation::sound(SoundRecipe::at(
                0x188,
                EffectAnchor::source(PointSelection::Attachment(8)),
            )))?;
            root.start(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(samples),
                    // The stage color bytes are cleared to black.
                    color: Vec3::ZERO,
                },
                target: ArenaTarget::Modulate,
            })?;
        }
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            let live = context
                .recipient_points
                .get(recipient)
                .and_then(|point| point.as_ref())
                .map(|point| point.position);
            if age == 0 {
                let source = context
                    .source
                    .as_ref()
                    .and_then(|source| source.attachments.get(8).cloned().flatten());
                if let (Some(lane), Some((source, target))) =
                    (self.lanes.get_mut(recipient), source.zip(live))
                {
                    let (source, target) = (native_vec(source), native_vec(target));
                    lane.flight = Some((source, ((target - source) / STEPS as f32).trunc()));
                }
            }
            if (19..38).contains(&age) {
                if let (Some(lane), Some(live)) = (self.lanes.get_mut(recipient), live) {
                    let center = native(live);
                    for _ in 0..3 {
                        let point = center + jitter(context);
                        let bank = SPARKLES[context.random.random_range(0..3)].asset.0;
                        let velocity = drift(context, 120);
                        lane.sparkles.push(Mote {
                            point,
                            velocity,
                            bank,
                            scale: 0x2000,
                            age: 0,
                        });
                    }
                    if age < 28 {
                        for _ in 0..3 {
                            let point = center + jitter(context);
                            let bank = GLOW + context.random.random_range(0..7);
                            let scale = 0x1000 + (context.random.random_range(0..3) << 11);
                            let velocity = drift(context, 60);
                            lane.glows.push(Mote {
                                point,
                                velocity,
                                bank,
                                scale,
                                age: 0,
                            });
                        }
                    }
                }
            }
            let Some(lane) = self.lanes.get_mut(recipient) else {
                continue;
            };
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
            if let Some((source, step)) = lane.flight {
                for start in [0, 3, 6] {
                    if let Some(local) = age.checked_sub(start).filter(|local| *local < STEPS) {
                        // Each shell starts 3 ticks after the previous one; keys 64 apart per start tick keep them apart.
                        let key = 64 * start as u16;
                        koudan1::shell(
                            &mut branch,
                            &SHELL,
                            source + step * local as f32,
                            local,
                            key,
                        )?;
                    }
                }
            }
            if age == 20 {
                branch.start(EffectOperation::RevealRecipient)?;
            }
            if age == 25 {
                if let Some(live) = live {
                    branch.start(EffectOperation::Mesh(MeshRecipe {
                        anchor: EffectAnchor::frame(ORIGIN_FRAME, live),
                        motion: Some(MeshMotion::Camera),
                        mesh: MeshAssetId(0),
                        animation: MeshAnimation::Samples(
                            (0..koudan1::DISC_TICKS).map(koudan1::disc).collect(),
                        ),
                        ..MeshRecipe::DEFAULT
                    }))?;
                }
                branch.start(EffectOperation::sound(SoundRecipe::at(
                    0x189,
                    EffectAnchor::recipient(PointSelection::Attachment(0)),
                )))?;
            }
            for mote in &mut lane.sparkles {
                draw(&mut branch, mote, mote.age as usize, 1.0)?;
                mote.point += mote.velocity;
                mote.age += 1;
            }
            lane.sparkles.retain(|mote| mote.age < SPARKLE_GROUPS);
            for mote in &mut lane.glows {
                let rgb = TRIG.sin(Angle(mote.age as i32 * 0x80)).mul(80);
                draw(&mut branch, mote, 0, color::modulation(rgb))?;
                mote.scale += 0x180;
                mote.point += mote.velocity;
                mote.age += 1;
            }
            lane.glows.retain(|mote| mote.age < GLOW_TICKS);
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)?,
        ))
    }
}

/// Samples a native offset in `[-800, 799]` per axis.
fn jitter(context: &mut EffectContext) -> IVec3 {
    IVec3::new(
        context.random.random_range(-800..800),
        context.random.random_range(-800..800),
        context.random.random_range(-800..800),
    )
}

/// Samples a native velocity of radius `radius` in the XY plane turned about native Y.
fn drift(context: &mut EffectContext, radius: i32) -> IVec3 {
    let angle = context.random.random_range(0..0x1000);
    let turn = context.random.random_range(0..0x1000);
    let x = TRIG.cos(Angle(angle)).mul(radius);
    let y = TRIG.sin(Angle(angle)).mul(radius);
    IVec3::new(
        TRIG.cos(Angle(turn)).mul(x),
        y,
        TRIG.sin(Angle(turn)).mul(-x),
    )
}

/// Draws `mote` for a battle frame with source frame `frame` and neutral-relative brightness `color`.
fn draw(branch: &mut Branch<'_>, mote: &Mote, frame: usize, color: f32) -> Result<()> {
    branch.start(EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::frame(ORIGIN_FRAME, world(mote.point)).unshifted(),
            assets: SpriteChoice::Fixed(SpriteAssetId(mote.bank)),
            // Sparkle banks 13..=15 use rows 14..=16 and glow banks 16..=22 rows 17..=23.
            palettes: SpriteChoice::Fixed((mote.bank + 1) as u8),
            playback: SpritePlayback::Hold {
                frame: SpriteChoice::Fixed(frame),
                ticks: 1,
            },
            scale: SpriteScale::uniform(Q12(mote.scale).to_f32()),
            color: SpriteColor::gray(color),
            ..SpriteRecipe::DEFAULT
        },
        count: 1,
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: Vec3::ZERO },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        ..ParticleRecipe::DEFAULT
    }))?;
    Ok(())
}
