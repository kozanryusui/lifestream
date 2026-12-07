//! Defines Lucky Girl's `LUCKY` sign, moving heart trail and recipient hearts.
//!
//! [`LuckyGirl`] captures a point native `800` above the source's first
//! attachment. The `LUCKY` sign and the moving heart draw there; the heart and
//! its trail move in camera axes around that point's live view position. Each
//! recipient then shows a pulsing heart, and every result reveals at age 55.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Captures the point above the source. |
//! | 6..=56 | Draws `LUCKY` with Q12 scale `0xc00`; gray rises by 16 per frame to 128, holds and falls from age 48. |
//! | 14 | Plays sound `0x10d` at the point. |
//! | 14..=34 | Draws the moving heart and up to four trail copies at its earlier positions. |
//! | 30 | Plays sound `0x11c` at the target-mask center. |
//! | 30..=42 | Draws a pulsing heart at each recipient's first attachment. |
//! | 55 | Reveals every recipient. |
//! | 60 | Returns. |
//!
//! # Coordinate space
//!
//! Moving heart positions are native camera-local units: X right, Y down and
//! Z forward from the point's view position. They convert to a Bevy camera
//! plane offset `(x, -y) * 0.01` and a forward distance `z * 0.01`. The
//! current heart moves Z by `-(scale >> 3)` toward the camera; trail copies
//! keep the recorded Z.
//!
//! Every sprite selects group 0 of its table. Raw gray `g` displays as
//! `min(2 * g, 255) / 255`.

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::color;
use lifestream_battle::authoring::{
    asset::{EffectAsset, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorRadial, EffectAnchor, EffectOperation, FrameHeading, FrameRecipe, FrameSlot,
        PointSelection, RadialSample, SoundRecipe, SpriteAngle, SpriteAssetId, SpriteChoice,
        SpriteColor, SpritePlayback, SpriteRecipe, SpriteSample, SpriteScale, SpriteTrack,
        TrackPlane,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};
use lifestream_fixed::{Angle, Trig, Q12};

use anyhow::Result;
use bevy::prelude::*;
use std::sync::Arc;

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F32Round;

/// Identifies the `LUCKY` sign bank.
const LUCKY: usize = 0;

/// Identifies the `HEART` bank.
const HEART: usize = 1;

/// Identifies the frame at the point above the source.
const POINT: usize = 0;

/// Declares the `LUCKY` and `HEART` tables, additive with descriptor flags `0x2a39`.
pub(crate) static LUCKY_GIRL: EffectScript = EffectScript {
    name: "lucky-girl",
    assets: &[
        EffectAsset::Sprite(SpriteSource::new(
            LUCKY,
            "ff7/data/battle/lucky.s",
            SpriteTextures::Single("ff7/data/battle/lucky00.tex"),
            SpriteFrames::Range { start: 0, end: 1 },
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            HEART,
            "ff7/data/battle/limit/lgirl/heart.s",
            SpriteTextures::Single("ff7/data/battle/heart01.tex"),
            SpriteFrames::Range { start: 0, end: 1 },
            EffectBlend::Additive,
        )),
    ],
    entries: &EffectScriptEntry::start(&LuckyGirl),
};

/// Plays the sign, the moving heart and the recipient hearts, then reveals every result.
#[derive(Clone, Copy)]
struct LuckyGirl;

/// Defines the age that starts the `LUCKY` sign.
const SIGN_AGE: u32 = 6;

/// Defines the `LUCKY` draws, ages `0..=50`.
const SIGN_DRAWS: u16 = 51;

/// Defines the age that starts the moving heart.
const HEART_AGE: u32 = 14;

/// Defines the moving heart draws, ages `0..=20`.
const HEART_DRAWS: usize = 21;

/// Defines the largest number of trail copies; the history keeps five points.
const TRAIL: usize = 4;

/// Defines the age that starts the recipient hearts.
const PULSE_AGE: u32 = 30;

/// Defines the recipient heart draws, ages `0..=12`.
const PULSE_DRAWS: usize = 13;

/// Defines the reveal age of every recipient.
const REVEAL_AGE: u32 = 55;

/// Defines the return age.
const LAST_AGE: u32 = 60;

impl EffectBehavior for LuckyGirl {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let mut effect = context.branch(None, 0);
        if age == 0 {
            // The point is native 800 above the source's first attachment (Bevy +8.0).
            effect.start(EffectOperation::CaptureFrame(FrameRecipe {
                slot: FrameSlot(POINT),
                origin: EffectAnchor::source(PointSelection::Attachment(0)),
                axes: Vec3::ONE,
                heading: FrameHeading::Direction(Vec3::Z),
                offset: Vec3::new(0.0, 800.0 * BATTLE_SCALE, 0.0),
                reach: None,
                floor: false,
            }))?;
        }
        if age == SIGN_AGE {
            effect.start(EffectOperation::Sprite(sign()))?;
        }
        if age == HEART_AGE {
            effect.start(EffectOperation::sound(SoundRecipe::at(
                0x10d,
                EffectAnchor::frame(POINT, Vec3::ZERO),
            )))?;
        }
        // Trail copy k first draws on heart age k.
        if (HEART_AGE..=HEART_AGE + TRAIL as u32).contains(&age) {
            let rank = (age - HEART_AGE) as usize;
            effect.start(EffectOperation::Sprite(heart(rank)))?;
        }
        if age == PULSE_AGE {
            effect.start(EffectOperation::sound(SoundRecipe::at(
                0x11c,
                EffectAnchor::INVOCATION,
            )))?;
            for recipient in 0..context.recipients {
                context
                    .branch(Some(recipient), 0)
                    .start(EffectOperation::Sprite(pulse()))?;
            }
        }
        if age == REVEAL_AGE {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age >= LAST_AGE))
    }
}

/// Builds the `LUCKY` sign at the point with Q12 scale `0xc00`.
///
/// The sign moves along the camera ray by native `-(0xc00 >> 3) = -384`.
fn sign() -> SpriteRecipe {
    let colors: Vec<Vec4> = (0..i32::from(SIGN_DRAWS))
        .map(|age| {
            Vec3::splat(color::modulation(match age {
                0..8 => age * 16,
                8..42 => 128,
                _ => 128 - (age - 42) * 16,
            }))
            .extend(1.0)
        })
        .collect();
    SpriteRecipe {
        assets: SpriteChoice::Fixed(SpriteAssetId(LUCKY)),
        playback: SpritePlayback::Hold {
            frame: SpriteChoice::Fixed(0),
            ticks: SIGN_DRAWS,
        },
        color: SpriteColor::Track(colors.into()),
        anchor: EffectAnchor {
            radial: AnchorRadial::Fixed {
                distance: -384.0 * BATTLE_SCALE,
            },
            ..EffectAnchor::frame(POINT, Vec3::ZERO)
        },
        scale: SpriteScale::uniform(Q12(0xc00).to_f32()),
        ..SpriteRecipe::DEFAULT
    }
}

/// Holds a moving heart draw in native camera-local units.
#[derive(Clone)]
struct HeartDraw {
    /// Camera-local position before the draw.
    position: IVec3,
    /// Q12 scale.
    scale: i32,
    /// Raw gray byte.
    gray: i32,
}

/// Simulates the moving heart for its 21 draws.
///
/// The heart starts at `(230, -270, -600)` with Q12 scale 409, path speed 60,
/// amplitude 200, angle `0x800` and angle speed 500. After each draw the base
/// X/Y move along native angle `0x514` by the speed, the speed and amplitude
/// grow by 1/16, Y adds `amplitude * sin(angle)`, the scale adds 409, the
/// angle adds its speed and the angle speed loses 1/16.
fn heart_draws() -> Vec<HeartDraw> {
    let (mut x, mut y, z) = (230, -270, -600);
    let (mut base_x, mut base_y) = (x, y);
    let mut amplitude: i32 = 200;
    let mut speed: i32 = 60;
    let mut scale = 409;
    let mut angle = 0x800;
    let mut turn: i32 = 500;
    (0..HEART_DRAWS as i32)
        .map(|age| {
            let draw = HeartDraw {
                position: IVec3::new(x, y, z),
                scale,
                gray: match age {
                    0..6 => age * 21,
                    6..14 => 128,
                    _ => 128 - (age - 14) * 21,
                },
            };
            base_x -= TRIG.sin(Angle(0x514)).mul(speed);
            base_y += TRIG.cos(Angle(0x514)).mul(speed);
            speed += speed >> 4;
            x = base_x;
            y = base_y + TRIG.sin(Angle(angle)).mul(amplitude);
            amplitude += amplitude >> 4;
            scale += 409;
            angle += turn;
            turn -= turn >> 4;
            draw
        })
        .collect()
}

/// Builds the moving heart (`rank` 0) or its trail copy `rank` in `1..=4`.
///
/// Trail copy `k` first draws on heart age `k` at the position of `k` draws
/// earlier. Each step from the current heart changes scale and gray to
/// `trunc(value / 3) * 2`.
fn heart(rank: usize) -> SpriteRecipe {
    let draws = heart_draws();
    let samples: Vec<(SpriteSample, Vec4)> = (rank..HEART_DRAWS)
        .filter_map(|age| {
            let current = draws.get(age)?;
            let recorded = draws.get(age - rank)?;
            let (mut scale, mut shade) = (current.scale, current.gray);
            for _ in 0..rank {
                scale = scale / 3 * 2;
                shade = shade / 3 * 2;
            }
            let mut position = recorded.position;
            if rank == 0 {
                position.z -= scale >> 3;
            }
            Some((
                SpriteSample {
                    // Native camera Y points down; the Bevy camera plane's Y points up.
                    offset: Vec2::new(position.x as f32, -position.y as f32) * BATTLE_SCALE,
                    scale: Vec2::splat(Q12(scale).to_f32()),
                    roll: 0.0,
                    radial: RadialSample::Depth {
                        distance: position.z as f32 * BATTLE_SCALE,
                    },
                },
                Vec3::splat(color::modulation(shade)).extend(1.0),
            ))
        })
        .collect();
    let colors: Vec<Vec4> = samples.iter().map(|(_, color)| *color).collect();
    let samples: Vec<SpriteSample> = samples.into_iter().map(|(sample, _)| sample).collect();
    SpriteRecipe {
        assets: SpriteChoice::Fixed(SpriteAssetId(HEART)),
        playback: SpritePlayback::Hold {
            frame: SpriteChoice::Fixed(0),
            ticks: (HEART_DRAWS - rank) as u16,
        },
        color: SpriteColor::Track(colors.into()),
        anchor: EffectAnchor::frame(POINT, Vec3::ZERO).unshifted(),
        track: Some(Arc::new(SpriteTrack {
            samples: samples.into(),
            orientation: SpriteAngle::Fixed { angle: 0.0 },
            plane: TrackPlane::Camera,
        })),
        ..SpriteRecipe::DEFAULT
    }
}

/// Builds a recipient heart that pulses at the recipient's first attachment.
///
/// The Q12 scale starts at zero; after each draw it becomes
/// `0x4b00 * sin(angle) >> 12`, the angle adds its speed and the speed loses
/// `trunc(speed / 6)`. Angle and speed start at `0x15e`. The heart moves along
/// the camera ray by `-(scale >> 3)`. Gray holds 128 for six draws, then falls
/// by 21 per draw.
fn pulse() -> SpriteRecipe {
    let mut scale = 0;
    let mut angle = 0x15e;
    let mut speed = 0x15e;
    let mut samples = Vec::with_capacity(PULSE_DRAWS);
    let mut colors = Vec::with_capacity(PULSE_DRAWS);
    for age in 0..PULSE_DRAWS as i32 {
        samples.push(SpriteSample {
            offset: Vec2::ZERO,
            scale: Vec2::splat(Q12(scale).to_f32()),
            roll: 0.0,
            radial: RadialSample::Offset {
                distance: -((scale >> 3) as f32) * BATTLE_SCALE,
            },
        });
        colors.push(
            Vec3::splat(color::modulation(if age < 6 {
                128
            } else {
                128 - (age - 6) * 21
            }))
            .extend(1.0),
        );
        scale = TRIG.sin(Angle(angle)).mul(0x4b00);
        angle += speed;
        speed -= speed / 6;
    }
    SpriteRecipe {
        assets: SpriteChoice::Fixed(SpriteAssetId(HEART)),
        playback: SpritePlayback::Hold {
            frame: SpriteChoice::Fixed(0),
            ticks: PULSE_DRAWS as u16,
        },
        color: SpriteColor::Track(colors.into()),
        anchor: EffectAnchor::recipient(PointSelection::Attachment(0)).unshifted(),
        track: Some(Arc::new(SpriteTrack {
            samples: samples.into(),
            orientation: SpriteAngle::Fixed { angle: 0.0 },
            plane: TrackPlane::Camera,
        })),
        ..SpriteRecipe::DEFAULT
    }
}
