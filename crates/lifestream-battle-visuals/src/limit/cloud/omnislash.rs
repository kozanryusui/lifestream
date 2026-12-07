//! Defines Omnislash's charge, flashes, fifteen strike impacts and closing flash.
//!
//! [`Omnislash`] runs a single timeline. The acting actor charges inside two
//! spinning cylinders and a shrinking flash. Fifteen strikes follow; each one
//! reveals its result occurrence and plays hit sprites, a ring, radial lines
//! and optional wave and flash meshes at the occurrence's recipient. A rising
//! flash and a white screen pulse close the Limit.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Starts the stage color raw RGB `(96, 0, 0)`, whose fade rises over ten frames, and the two 60-frame charge cylinders; sound `0x28e`. Smoke rises from the cylinders through age 47. |
//! | 18..=60, 185..=235, 245..=270 | Holds the acting actor's motion frame; its actor stream waits on the frames after each start age through each end age. |
//! | 20 | Starts the 40-frame shrinking FLASH_2 above the acting actor; it births 18 LINE_2 rays on its ages 10 through 27. Sound `0x188`. |
//! | 30 | Stops sound `0x28e`. |
//! | 69 | Plays sound `0x1a`. |
//! | 69..=71 | Moves the acting actor a quarter of the way toward strike 0's placement per frame. |
//! | 74..=169 | Starts strike `n` at its start age: places the acting actor ([`place`]) and starts its trail on the next frame; four smoke sprites rise at the acting actor. |
//! | 75..=243 | Reveals occurrence `n` at its result age and plays its impact. Strikes 0..=12 change the stage color; strike 13 hides the stage. |
//! | 169 | Starts the two LIGHT_1 sprites in the upper screen center. |
//! | 170..=254 | Births 0 to 9 camera-local LINE_4 streaks per frame ([`streaks`]). |
//! | 171 | Starts the 16-frame AIR_2 wave at the acting actor's feet; sound `0x30`. Smoke rises through age 180. |
//! | 185 | Starts the 40-frame growing FLASH_2 below the acting actor's point; it births 28 LINE_3 rays. Sound `0x241`. |
//! | 219 | Plays sound `0x189`. |
//! | 250 | Starts the 20-frame additive gray screen overlay ([`overlay`]). |
//! | 265 | Clears the stage color and shows the stage again. |
//! | 280 | Ends the effect. |
//! | 286 | The actor stream returns the acting actor to the formation, which ends the last placement. |
//!
//! # Strikes
//!
//! | Strike | Start | Result | Hit sprite scale | Hit sprite frames | Ring scale | Ring roll | Radial lines | Wave scale |
//! | --- | --- | --- | --- | --- | --- | --- | --- | --- |
//! | 0 | 74 | 75 | `0x2000` | 3 | `0x1800` | `0x400` | 0 | none |
//! | 1 | 79 | 80 | `0x2100` | 3 | `0x1900` | `0x200` | 0 | none |
//! | 2 | 85 | 86 | `0x2200` | 3 | `0x1a00` | upright | 16 | none |
//! | 3 | 91 | 95 | `0x2300` | 3 | `0x1b00` | `0x400` | 20 | none |
//! | 4 | 99 | 101 | `0x2400` | 4 | `0x1c00` | 0 | 24 | `0x4000` |
//! | 5 | 105 | 107 | `0x2500` | 4 | `0x1d00` | `0x200` | 28 | `0x6000` |
//! | 6 | 112 | 115 | `0x2600` | 4 | `0x1e00` | upright | 32 | `0x7f00` |
//! | 7 | 120 | 121 | `0x2700` | 4 | `0x1f00` | `0x400` | 36 | `0x7f00` |
//! | 8 | 125 | 126 | `0x2800` | 5 | `0x2000` | `-0x200` | 40 | `0x7f00` |
//! | 9 | 131 | 132 | `0x2900` | 5 | `0x2100` | upright | 44 | `0x7f00` |
//! | 10 | 137 | 141 | `0x2a00` | 5 | `0x2200` | 0 | 48 | `0x7f00` |
//! | 11 | 145 | 147 | `0x2b00` | 5 | `0x2300` | `0x400` | 48 | `0x7f00` |
//! | 12 | 151 | 153 | `0x2c00` | 5 | `0x2400` | `0x200` | 48 | `0x7f00` |
//! | 13 | 158 | 161 | `0x2d00` | 5 | `0x2500` | `-0x200` | 48 | `0x7f00` |
//! | 14 | 169 | 243 | `0x3000` | 7 | four RING_2 | | 30 | none |
//!
//! "Upright" rings stand on native pitch `0x400`; other rings lie flat and roll
//! by the listed native angle. Strikes 5 through 14 add an eight-frame FLASH_1.
//! The final strike draws four RING_2 rings rolled by `0`, `0x200`, `0x400` and
//! `0x600` and 30 faster lines in random directions.
//!
//! # Stage color
//!
//! The stage color multiplies the arena by white mixed toward the color by the
//! stage fade. Each strike's result sets a new color at full fade:
//!
//! | Strike | 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 |
//! | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
//! | Raw RGB | `32,96,96` | `96,96,16` | `96,16,96` | `96,64,8` | `32,32,96` | `32,96,32` | `64,16,32` | `32,64,16` | `32,16,64` | `32,16,8` | `8,32,16` | `8,16,32` | `16,0,8` |
//!
//! Strike 13 hides the stage until age 265.
//!
//! # Placement and trail
//!
//! A strike places the acting actor at the recipient's ground X/Z, offset
//! along native Z by `extent + 1500` toward the acting actor's position at age
//! 0, and turns it to native yaw `0` or `0x800` so it faces the recipient.
//! Each placement holds until the next strike; the last holds until age 286.
//! The ring yaw of a flat ring is the placement yaw.
//!
//! The trail samples the weapon root and native weapon-local `(0, 0, -800)`
//! from the frame after a strike's start until the frame before the next
//! start; the last trail samples ages 170..=261. Its sections draw as
//! Bloodfest's trail.
//!
//! # Differences from the original
//!
//! - The original trail also samples on the next strike's start frame; as in
//!   Bloodfest, Lifestream stops one sample earlier instead of joining both
//!   placements.

use super::super::yuffie::edge_trail;
use crate::native::world;
use lifestream_battle::authoring::{color, BATTLE_RATE, BATTLE_SCALE};
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::{angular_rate, euler_xyz};
use lifestream_battle::authoring::{
    asset::{
        EffectAsset, MeshSource, QuadSource, SpriteFrames, SpriteSource, SpriteTextures,
        TextureSource, TubeSource,
    },
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        ActorLease, ActorLeaseKind, AnchorSlot, ArenaFadeRecipe, ArenaTarget, EffectAnchor,
        EffectOperation, FrameHeading, FrameReach, FrameRecipe, FrameSlot, LockRelease,
        MeshAnimation, MeshAssetId, MeshMotion, MeshRecipe, MeshSample, MeshTexture, MotionFacing,
        ParticleDistribution, ParticleIntegrator, ParticleRecipe, ParticleResponse, PointSelection,
        RadialBurst, ScalarCurve, ScreenOrigin, SoundRecipe, SoundVoice, SpriteAngle,
        SpriteAssetId, SpriteChoice, SpriteColor, SpritePlayback, SpriteRecipe, SpriteRotation,
        SpriteScale, StageCoincident, StageFollow, StageHinge, StageOrigin, StagePhase,
        StageRecipe, StageSelection, TextureAssetId, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};
use lifestream_render::model::ModelDepth;

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_types::SoundChannel;
use rand::RngExt;
use std::{
    borrow::Cow,
    f32::consts::{PI, TAU},
};

const CHARGE_SOUND: u16 = 0x28e;
const CHARGE_FLASH_SOUND: u16 = 0x188;
const APPROACH_SOUND: u16 = 0x1a;
const AIR_WAVE_SOUND: u16 = 0x30;
const CLOSING_FLASH_SOUND: u16 = 0x241;
const CLOSING_SOUND: u16 = 0x189;

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F32Trunc;

/// Declares Omnislash's meshes, cylinder texture and sprite banks.
pub(crate) static OMNISLASH: EffectScript = EffectScript {
    name: "omnislash",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            scale: 100.0,
            ..MeshSource::new(
                RING_1,
                "ff7/data/battle/limit/busin/ring_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 50.0,
            ..MeshSource::new(
                RING_2,
                "ff7/data/battle/limit/busin/ring_2.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(
                LINE_1,
                "ff7/data/battle/limit/busin/line_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(
                FLASH_1,
                "ff7/data/battle/limit/busin/flash_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 100.0,
            cull: false,
            ..MeshSource::new(
                FLASH_2,
                "ff7/data/battle/limit/busin/flash_2.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 200.0,
            ..MeshSource::new(
                LINE_2,
                "ff7/data/battle/limit/busin/line_2.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            texture_directory: Some("ff7/data/battle/limit/busin"),
            scale: 25.0,
            cull: false,
            ..MeshSource::new(
                AIR_2,
                "ff7/data/battle/air_2.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 50.0,
            ..MeshSource::new(
                SONIC_1,
                "ff7/data/battle/limit/busin/sonic_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 200.0,
            ..MeshSource::new(
                LINE_3,
                "ff7/data/battle/line_3.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 200.0,
            cull: false,
            ..MeshSource::new(
                LINE_4,
                "ff7/data/battle/line_4.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Quad(QuadSource::viewport(
            MeshAssetId(OVERLAY),
            EffectBlend::Additive,
        )),
        EffectAsset::Tube(TubeSource {
            asset: MeshAssetId(CYLINDER),
            // Native radius 100 and height 400 convert at scale 0.01.
            radii: Vec2::ONE,
            height: 4.0,
            cells: UVec2::new(32, 1),
            // U advances 8 of 256 texels per sector; V spans rows 128 through 255.
            uv: Rect {
                min: Vec2::new(0.0, 0.5),
                max: Vec2::ONE,
            },
            repeats: 1,
            blend: EffectBlend::Additive,
            depth: ModelDepth::Automatic,
        }),
        EffectAsset::Texture(TextureSource {
            asset: TextureAssetId(0),
            texture: "ff7/data/battle/bushin01.tex",
            palette: 0,
        }),
        EffectAsset::Sprite(SpriteSource::new(
            HIT,
            "ff7/data/battle/limit/busin/hit_1.s",
            SpriteTextures::Single("ff7/data/battle/bushin00.tex"),
            SpriteFrames::Range { start: 0, end: 8 },
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            SMOKE,
            "ff7/data/battle/limit/busin/smoke_1.s",
            SpriteTextures::Single("ff7/data/battle/bushin01.tex"),
            SpriteFrames::Range { start: 0, end: 8 },
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            LIGHT,
            "ff7/data/battle/light_1.s",
            SpriteTextures::Single("ff7/data/battle/limit/busin/light_1.tex"),
            SpriteFrames::Range { start: 0, end: 1 },
            EffectBlend::Additive,
        )),
    ],
    entries: &EffectScriptEntry::start(&Omnislash { initial: None }),
};

/// Identifies the strike ring mesh.
const RING_1: usize = 0;

/// Identifies the final strike's ring mesh.
const RING_2: usize = 1;

/// Identifies the radial line mesh.
const LINE_1: usize = 2;

/// Identifies the strike flash mesh.
const FLASH_1: usize = 3;

/// Identifies the charge and closing flash mesh.
const FLASH_2: usize = 4;

/// Identifies the charge flash's ray mesh.
const LINE_2: usize = 5;

/// Identifies the closing wave mesh.
const AIR_2: usize = 6;

/// Identifies the strike wave mesh.
const SONIC_1: usize = 7;

/// Identifies the closing flash's ray mesh.
const LINE_3: usize = 8;

/// Identifies the generated charge cylinder.
const CYLINDER: usize = 9;

/// Identifies the camera-local streak mesh.
const LINE_4: usize = 10;

/// Identifies the additive gray screen overlay quad.
const OVERLAY: usize = 11;

/// Identifies the eight-group HIT_1 bank.
const HIT: usize = 0;

/// Identifies the eight-group SMOKE_1 bank.
const SMOKE: usize = 1;

/// Identifies the single-group LIGHT_1 bank.
const LIGHT: usize = 2;

/// Defines the age that ends the effect; the original's last update is age 279.
const END_AGE: u32 = 280;

/// Defines the age at which the actor stream returns the acting actor to the formation.
const FORMATION_AGE: u32 = 286;

/// Defines the first of the three approach frames before strike 0.
const APPROACH_AGE: u32 = 69;

/// Defines the final trail's sample count: the sixteenth timing word `219` minus strike 14's `127`.
const FINAL_TRAIL: u16 = 92;

/// Lists the motion holds as start age and lease ticks.
///
/// The bit set at a start age holds the actor steps through the clearing age
/// (60, 235 and 270), `end - start + 1` ticks.
const HOLDS: [(u32, u16); 3] = [(18, 43), (185, 51), (245, 26)];

/// Identifies the slot of each strike branch that saves the acting actor's placement at age 0.
const INITIAL: usize = 0;

/// Identifies the frame slot of a strike placement.
const PLACEMENT: usize = 0;

/// Defines a strike's schedule and impact sizes from the original strike table.
struct Strike {
    /// Invocation age that starts the strike.
    start: u32,
    /// Invocation age that reveals the strike's occurrence.
    result: u32,
    /// Native Q12 scale of the RING_1 ring.
    ring: u16,
    /// Native ring roll; `None` stands the ring upright on pitch `0x400`.
    roll: Option<i16>,
    /// Native Q12 scale of the HIT_1 sprites.
    hit: u16,
    /// Frames that birth a HIT_1 sprite.
    hits: u32,
    /// Radial LINE_1 count.
    lines: u32,
    /// Native Q12 scale of the SONIC_1 wave; zero draws no wave.
    wave: u16,
}

/// Lists the fifteen strikes in occurrence order.
const STRIKES: [Strike; 15] = [
    strike(74, 75, 6144, Some(1024), 8192, 3, 0, 0),
    strike(79, 80, 6400, Some(512), 8448, 3, 0, 0),
    strike(85, 86, 6656, None, 8704, 3, 16, 0),
    strike(91, 95, 6912, Some(1024), 8960, 3, 20, 0),
    strike(99, 101, 7168, Some(0), 9216, 4, 24, 16384),
    strike(105, 107, 7424, Some(512), 9472, 4, 28, 24576),
    strike(112, 115, 7680, None, 9728, 4, 32, 32512),
    strike(120, 121, 7936, Some(1024), 9984, 4, 36, 32512),
    strike(125, 126, 8192, Some(-512), 10240, 5, 40, 32512),
    strike(131, 132, 8448, None, 10496, 5, 44, 32512),
    strike(137, 141, 8704, Some(0), 10752, 5, 48, 32512),
    strike(145, 147, 8960, Some(1024), 11008, 5, 48, 32512),
    strike(151, 153, 9216, Some(512), 11264, 5, 48, 32512),
    strike(158, 161, 9472, Some(-512), 11520, 5, 48, 32512),
    strike(169, 243, 12288, Some(0), 12288, 7, 30, 0),
];

/// Builds a strike table row.
#[allow(clippy::too_many_arguments)]
const fn strike(
    start: u32,
    result: u32,
    ring: u16,
    roll: Option<i16>,
    hit: u16,
    hits: u32,
    lines: u32,
    wave: u16,
) -> Strike {
    Strike {
        start,
        result,
        ring,
        roll,
        hit,
        hits,
        lines,
        wave,
    }
}

/// Identifies the final strike, which plays the four-ring burst.
const FINAL: usize = 14;

/// Selects the acting actor's first attachment point.
const SOURCE: EffectAnchor = EffectAnchor::source(PointSelection::Attachment(0));

/// Selects the acting actor's attachment 6, which the flashes follow.
const FLASH_POINT: EffectAnchor = EffectAnchor::source(PointSelection::Attachment(6));

/// Selects the acting actor's attachment 11, where strike smoke rises.
const SMOKE_POINT: EffectAnchor = EffectAnchor::source(PointSelection::Attachment(11));

/// Plays the Omnislash timeline.
///
/// Action bindings must supply the fifteen strike occurrences in order; extra
/// strikes without an occurrence play no impact.
#[derive(Clone)]
struct Omnislash {
    /// Behavior-owned acting actor placement at age 0, in Bevy world units.
    initial: Option<Vec3>,
}

impl EffectBehavior for Omnislash {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            self.initial = context.source.as_ref().map(|source| source.placement);
            // Strike frames sample the saved placement in their recipient branches.
            for recipient in 0..context.recipients.min(STRIKES.len()) {
                context
                    .branch(Some(recipient), 0)
                    .start(EffectOperation::CaptureAnchor {
                        slot: AnchorSlot(INITIAL),
                        anchor: EffectAnchor::source(PointSelection::Placement),
                    })?;
            }
        }
        self.stage(context)?;
        let rays = match age {
            30..=47 => vec![context.random.random_range(0..0x1000)],
            185..=212 => vec![0],
            _ => Vec::new(),
        };
        let impacts = impacts(context, age, self.initial)?;
        let streaks = match age.checked_sub(STREAK_AGE) {
            Some(birth) if birth < STREAK_BIRTHS => streaks(context, birth),
            _ => Vec::new(),
        };
        let recipients = context.recipients;
        let mut effect = context.branch(None, 0);
        match age {
            0 => {
                // The battle lock ends when the owner returns.
                effect.start(EffectOperation::LockBattle(LockRelease::Ticks(
                    END_AGE as u16,
                )))?;
                effect.start(EffectOperation::ArenaFade {
                    recipe: stage_color(INITIAL_TINT, true, STRIKES[0].result),
                    target: ArenaTarget::Modulate,
                })?;
                effect.start(EffectOperation::Mesh(cylinder(6.0, 128.0)))?;
                effect.start(EffectOperation::Mesh(cylinder(7.0, 196.0)))?;
                effect.start(EffectOperation::sound(SoundRecipe::at(
                    CHARGE_SOUND,
                    SOURCE,
                )))?;
            }
            20 => {
                effect.start(EffectOperation::Mesh(charge_flash()))?;
                effect.start(EffectOperation::Sound {
                    voice: SoundVoice::Channel(SoundChannel::Channel2),
                    recipe: SoundRecipe::at(CHARGE_FLASH_SOUND, SOURCE),
                })?;
            }
            // Sound zero on channel 1 stops the charge sound.
            30 => effect.start(EffectOperation::StopSound(SoundChannel::Channel1))?,
            69 => effect.start(EffectOperation::sound(SoundRecipe::at(
                APPROACH_SOUND,
                SOURCE,
            )))?,
            169 => {
                for (scale, turn) in [(4.0, -1.0), (3.0, 1.0)] {
                    effect.start(EffectOperation::Sprite(light(scale, turn)))?;
                }
            }
            171 => {
                effect.start(EffectOperation::Mesh(air_wave()))?;
                effect.start(EffectOperation::sound(SoundRecipe::at(
                    AIR_WAVE_SOUND,
                    SOURCE,
                )))?;
            }
            185 => {
                effect.start(EffectOperation::Mesh(closing_flash()))?;
                effect.start(EffectOperation::sound(SoundRecipe::at(
                    CLOSING_FLASH_SOUND,
                    SOURCE,
                )))?;
            }
            219 => effect.start(EffectOperation::sound(SoundRecipe::at(
                CLOSING_SOUND,
                SOURCE,
            )))?,
            OVERLAY_AGE => effect.start(EffectOperation::Mesh(overlay()))?,
            _ => {}
        }
        if age < 48 {
            // The charge cylinder raises four smoke sprites per frame at radial speed 600.
            effect.start(EffectOperation::ParticleBurst(smoke(
                SOURCE.ground(),
                600.0,
                -100.0,
                4,
            )))?;
        }
        if (69..72).contains(&age) {
            effect.start(EffectOperation::ParticleBurst(smoke(
                SOURCE.ground(),
                200.0,
                -100.0,
                2,
            )))?;
        }
        if (171..181).contains(&age) {
            effect.start(EffectOperation::ParticleBurst(smoke(
                SMOKE_POINT,
                100.0,
                100.0,
                1,
            )))?;
        }
        if STRIKES.iter().any(|strike| strike.start == age) {
            effect.start(EffectOperation::ParticleBurst(smoke(
                SMOKE_POINT,
                200.0,
                -100.0,
                4,
            )))?;
        }
        for (index, strike) in STRIKES.iter().enumerate().take(recipients) {
            if age != strike.result {
                continue;
            }
            let next = STRIKES
                .get(index + 1)
                .map_or(UNHIDE_AGE, |next| next.result);
            if let Some(tint) = TINTS.get(index) {
                effect.start(EffectOperation::ArenaFade {
                    recipe: stage_color(*tint, false, next - age),
                    target: ArenaTarget::Modulate,
                })?;
            } else if index == HIDE_STRIKE {
                // Strike 13 hides the stage passes until age 265 clears them.
                effect.start(EffectOperation::hidden_stage((UNHIDE_AGE - age) as usize))?;
            }
        }
        for streak in streaks {
            effect.start(EffectOperation::Mesh(streak))?;
        }
        for roll in rays {
            if age < 185 {
                effect.start(EffectOperation::Mesh(ray(LINE_2, roll, 0, 7.0)))?;
            } else {
                effect.start(EffectOperation::Mesh(ray(LINE_3, roll, age - 185, -7.0)))?;
            }
        }
        for (recipient, operations) in impacts {
            let mut branch = context.branch(Some(recipient), 0);
            branch.start_all(operations)?;
        }
        Ok(Flow::until(age >= END_AGE))
    }
}

impl Omnislash {
    /// Starts this age's motion holds, approach, strike placements and trails.
    fn stage(&mut self, context: &mut EffectContext) -> Result<()> {
        let age = context.age;
        for (start, ticks) in HOLDS {
            if age == start {
                context
                    .branch(None, 0)
                    .start(EffectOperation::LeaseActors {
                        kind: ActorLeaseKind::HoldMotion,
                        lease: ActorLease {
                            selection: StageSelection::Source,
                            coincident: StageCoincident::Exclude,
                            ticks,
                        },
                    })?;
            }
        }
        if age == APPROACH_AGE && context.recipients > 0 {
            let approach = approach(context, self.initial)?;
            context
                .branch(None, 0)
                .start(EffectOperation::StageActors(approach))?;
        }
        for (index, strike) in STRIKES.iter().enumerate() {
            if index >= context.recipients {
                break;
            }
            let next = STRIKES.get(index + 1).map(|next| next.start);
            if age == strike.start {
                // Strike gaps stay below 120 frames, so the conversions are exact.
                place(
                    context,
                    index,
                    (next.unwrap_or(FORMATION_AGE) - strike.start) as u16,
                )?;
            }
            // The trail samples from the frame after the start until the frame before the next start.
            if age == strike.start + 1 {
                let samples = match next {
                    Some(next) => (next - strike.start - 1) as u16,
                    None => FINAL_TRAIL,
                };
                edge_trail(
                    context,
                    [
                        EffectAnchor::source_local(PointSelection::Weapon, Vec3::ZERO),
                        // Native weapon-local Z -800 converts to Bevy Z 8.
                        EffectAnchor::source_local(
                            PointSelection::Weapon,
                            Vec3::new(0.0, 0.0, 8.0),
                        ),
                    ],
                    samples,
                )?;
            }
        }
        Ok(())
    }
}

/// Reports whether strike `index` turns the acting actor to native yaw `0x800`.
///
/// The original compares the recipient's native Z with the acting actor's
/// native Z at age 0; a smaller recipient Z selects yaw zero. Bevy Z negates
/// native Z.
fn faces_back(context: &EffectContext, index: usize, initial: Option<Vec3>) -> Result<bool> {
    let initial = initial.context("omnislash requires the acting actor's placement")?;
    let target = context
        .recipient_points
        .get(index)
        .and_then(|point| point.as_ref())
        .context("omnislash requires each recipient's placement")?;
    Ok(-target.placement.z >= -initial.z)
}

/// Builds the approach toward strike 0's placement for ages 69..=73.
///
/// The original adds a quarter of the native X/Z difference, truncated per
/// axis, on each of ages 69, 70 and 71 and holds the result until strike 0
/// places the actor at age 74. Strike 0's placement lies `extent + 1500`
/// native units from recipient 0 along native Z, toward the acting actor.
fn approach(context: &EffectContext, initial: Option<Vec3>) -> Result<StageRecipe> {
    let start = initial.context("omnislash requires the acting actor's placement")?;
    let target = context
        .recipient_points
        .first()
        .and_then(|point| point.as_ref())
        .context("omnislash requires each recipient's placement")?;
    // Native yaw zero offsets native +Z, which is Bevy -Z.
    let side = if faces_back(context, 0, initial)? {
        1.0
    } else {
        -1.0
    };
    let goal = Vec3::new(
        target.placement.x,
        start.y,
        target.placement.z + side * (target.extent + 15.0),
    );
    // Native units are 100 per Bevy unit; the quarter truncates toward zero.
    let quarter = |delta: f32| (delta * 100.0) as i32 / 4;
    let step = Vec3::new(
        quarter(goal.x - start.x) as f32,
        0.0,
        quarter(goal.z - start.z) as f32,
    ) * BATTLE_SCALE;
    let length = step.length();
    let slide_axis = step.try_normalize().unwrap_or(Vec3::Z);
    let slide = |steps: f32| StagePhase {
        slide: ScalarCurve {
            start: length * steps,
            ..ScalarCurve::ZERO
        },
        ..StagePhase::HOLD
    };
    Ok(StageRecipe {
        selection: StageSelection::Source,
        coincident: StageCoincident::Exclude,
        follow: StageFollow::Off,
        anchor: EffectAnchor::INVOCATION,
        origin: StageOrigin::Birth,
        rotation: Quat::IDENTITY,
        hinge: StageHinge {
            axis: Vec3::Y,
            slide_axis,
            ..StageHinge::DEFAULT
        },
        phases: Cow::Owned(vec![
            slide(1.0),
            slide(2.0),
            StagePhase {
                ticks: 3,
                ..slide(3.0)
            },
        ]),
    })
}

/// Places the acting actor for strike `index` for `ticks` battle frames.
///
/// The frame starts at the recipient's ground position and faces along the
/// world Z direction whose projection toward the acting actor's age-0
/// placement is nonnegative; native distance `extent + 1500` converts to
/// `extent + 15` world units. The half turn makes the actor face the recipient.
fn place(context: &mut EffectContext, index: usize, ticks: u16) -> Result<()> {
    let mut branch = context.branch(Some(index), 0);
    branch.start(EffectOperation::CaptureFrame(FrameRecipe {
        slot: FrameSlot(PLACEMENT),
        origin: EffectAnchor::recipient(PointSelection::Index(0)).ground(),
        axes: Vec3::ONE,
        heading: FrameHeading::Axis {
            toward: EffectAnchor::saved(INITIAL),
            axis: Vec3::Z,
        },
        offset: Vec3::ZERO,
        reach: Some(FrameReach {
            padding: 15.0,
            limit: f32::MAX,
        }),
        floor: false,
    }))?;
    branch.start(EffectOperation::StageActors(StageRecipe {
        selection: StageSelection::Source,
        coincident: StageCoincident::Exclude,
        follow: StageFollow::Off,
        anchor: EffectAnchor::frame(PLACEMENT, Vec3::ZERO),
        origin: StageOrigin::Anchor,
        rotation: Quat::from_rotation_y(PI),
        hinge: StageHinge::DEFAULT,
        phases: Cow::Owned(vec![StagePhase {
            ticks,
            ..StagePhase::HOLD
        }]),
    }))
}

/// Defines the age that starts the gray screen overlay.
const OVERLAY_AGE: u32 = 250;

/// Defines the gray screen overlay's lifetime in battle frames.
const OVERLAY_TICKS: i32 = 20;

/// Defines the first age that draws LINE_4 streaks.
///
/// The screen emitter starts at age 169; streaks born on its frame draw from
/// the next frame.
const STREAK_AGE: u32 = 170;

/// Defines the screen emitter's birth frames.
const STREAK_BIRTHS: u32 = 85;

/// Defines the stage color from age 0 until strike 0's result, as raw RGB bytes.
const INITIAL_TINT: [u8; 3] = [96, 0, 0];

/// Lists the stage colors that strikes 0 through 12 set on their result ages, as raw RGB bytes.
const TINTS: [[u8; 3]; 13] = [
    [32, 96, 96],
    [96, 96, 16],
    [96, 16, 96],
    [96, 64, 8],
    [32, 32, 96],
    [32, 96, 32],
    [64, 16, 32],
    [32, 64, 16],
    [32, 16, 64],
    [32, 16, 8],
    [8, 32, 16],
    [8, 16, 32],
    [16, 0, 8],
];

/// Identifies the strike whose result hides the stage.
const HIDE_STRIKE: usize = 13;

/// Defines the age that clears the stage color, the stage fade and the stage hiding.
const UNHIDE_AGE: u32 = 265;

/// Collects the strike impact operations of age `age` for each occurrence.
///
/// A strike's impact starts on its result age; its HIT_1 sprites continue for
/// the strike's sprite frame count.
fn impacts(
    context: &mut EffectContext,
    age: u32,
    initial: Option<Vec3>,
) -> Result<Vec<(usize, Vec<EffectOperation>)>> {
    let mut impacts = Vec::new();
    for (index, strike) in STRIKES.iter().enumerate() {
        if index >= context.recipients {
            break;
        }
        let Some(local) = age.checked_sub(strike.result) else {
            continue;
        };
        let mut operations = Vec::new();
        if local < strike.hits {
            let size = context
                .recipient_points
                .get(index)
                .and_then(|point| point.as_ref())
                .map_or(0.0, |point| point.extent);
            operations.push(EffectOperation::ParticleBurst(hit(strike.hit, size)));
        }
        if local == 0 {
            operations.push(EffectOperation::RevealRecipient);
            let target = EffectAnchor::recipient(PointSelection::Attachment(0));
            if index == FINAL {
                for roll in [0, 0x200, 0x400, 0x600] {
                    operations.push(EffectOperation::Mesh(ring(
                        RING_2,
                        0x3000,
                        Quat::from_rotation_z(-Angle(roll).radians()),
                        150.0,
                        6.0,
                        0x111,
                    )));
                }
                for _ in 0..strike.lines {
                    let pitch = context.random.random_range(0..0x1000);
                    let yaw = context.random.random_range(0..0x1000);
                    let speed = context.random.random_range(400..600) as f32;
                    let scale = context.random.random_range(0x6000..0x8000) as f32;
                    // The `Rx * Ry * Rz` builder turns the native step (0, 0, speed).
                    let direction = euler_xyz(IVec3::new(pitch, yaw, 0));
                    operations.push(EffectOperation::Mesh(line(
                        direction * Vec3::NEG_Z * speed,
                        scale,
                    )));
                }
                // The first sound plays on channel 1, the second on channel 2.
                for (sound, channel) in [
                    (0x285, SoundChannel::Channel1),
                    (0x22a, SoundChannel::Channel2),
                ] {
                    operations.push(EffectOperation::Sound {
                        voice: SoundVoice::Channel(channel),
                        recipe: SoundRecipe::at(sound, target.clone()),
                    });
                }
            } else {
                // Native pitch and roll keep their sign around X and flip around Z; a
                // flat ring takes the placement yaw, whose native 0x800 is Bevy -pi.
                let yaw = if faces_back(context, index, initial)? {
                    -PI
                } else {
                    0.0
                };
                let rotation = match strike.roll {
                    Some(roll) => {
                        Quat::from_rotation_y(yaw)
                            * Quat::from_rotation_z(-f32::from(roll) * Angle::RADIANS_PER_UNIT)
                    }
                    None => Quat::from_rotation_x(TAU / 4.0),
                };
                operations.push(EffectOperation::Mesh(ring(
                    RING_1,
                    strike.ring,
                    rotation,
                    100.0,
                    4.0,
                    0x199,
                )));
                for line_index in 0..strike.lines {
                    let angle = line_index as f32 * TAU / strike.lines as f32;
                    let speed = context.random.random_range(200..400) as f32;
                    let scale = context.random.random_range(0x2000..0x8000) as f32;
                    // Lines spread in the ring's plane.
                    let direction = rotation * Vec3::new(angle.sin(), 0.0, angle.cos());
                    operations.push(EffectOperation::Mesh(line(direction * speed, scale)));
                }
                if strike.wave > 0 {
                    operations.push(EffectOperation::Mesh(sonic_wave(strike.wave)));
                }
                // The first sound plays on channel 1, the second on channel 2.
                for (sound, channel) in [
                    (0x13c, SoundChannel::Channel1),
                    (0x1b, SoundChannel::Channel2),
                ] {
                    operations.push(EffectOperation::Sound {
                        voice: SoundVoice::Channel(channel),
                        recipe: SoundRecipe::at(sound, target.clone()),
                    });
                }
            }
            if index >= 5 {
                operations.push(EffectOperation::Mesh(strike_flash()));
            }
        }
        if !operations.is_empty() {
            impacts.push((index, operations));
        }
    }
    Ok(impacts)
}

/// Defines a HIT_1 sprite at a jittered point of the branch recipient.
///
/// The jitter is `2 * (random % size) - size` native units on each axis for
/// the recipient's size; `reach` is that size in world units (native units at
/// scale 0.01). A recipient without a size gets no jitter.
fn hit(scale: u16, reach: f32) -> ParticleRecipe {
    ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
            scale: SpriteScale::uniform(Q12(i32::from(scale)).to_f32()),
            assets: SpriteChoice::Fixed(SpriteAssetId(HIT)),
            ..SpriteRecipe::DEFAULT
        },
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::BoxRange {
                min: Vec3::splat(-reach),
                max: Vec3::splat(reach),
            },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        ..ParticleRecipe::DEFAULT
    }
}

/// Defines a ring at the branch recipient that grows toward its scale and fades.
///
/// The growth starts at zero and adds `(limit - growth) / divisor` after each
/// frame; the scale is `scale * growth / limit`. RGB mixes toward black by
/// `age * fade / 0x1000`. RING_1 uses limit 100, divisor 4 and ten frames; RING_2
/// uses limit 150, divisor 6 and fifteen frames.
fn ring(
    mesh: usize,
    scale: u16,
    rotation: Quat,
    limit: f32,
    divisor: f32,
    fade: u32,
) -> MeshRecipe {
    let ticks = if limit > 100.0 { 15 } else { 10 };
    let mut growth = 0.0;
    let samples: Vec<MeshSample> = (0..ticks)
        .map(|age: u32| {
            let sample = MeshSample {
                transform: Transform::from_rotation(rotation)
                    .with_scale(Vec3::splat(Q12(i32::from(scale)).to_f32() * growth / limit)),
                display_mix: Vec4::new(0.0, 0.0, 0.0, Q12((age * fade) as i32).to_f32()),
                ..MeshSample::IDENTITY
            };
            growth += (limit - growth) / divisor;
            sample
        })
        .collect();
    MeshRecipe {
        mesh: MeshAssetId(mesh),
        anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Defines a LINE_1 line that flies from the branch recipient for ten frames.
///
/// `velocity` uses native units per frame in Bevy axes and converts as
/// `0.01 * 30` world units per second. The line's length scale is
/// `sin(age * 0xcc) * scale >> 12` for the native Q12 `scale`; its width scale
/// is `0x2000`.
fn line(velocity: Vec3, scale: f32) -> MeshRecipe {
    let samples: Vec<MeshSample> = (0..10_u32)
        .map(|age| {
            let length =
                (age as f32 * 0xcc as f32 * Angle::RADIANS_PER_UNIT).sin() * scale / 4096.0;
            MeshSample {
                transform: Transform::from_scale(Vec3::new(2.0, 1.0, length.max(0.001))),
                ..MeshSample::IDENTITY
            }
        })
        .collect();
    MeshRecipe {
        mesh: MeshAssetId(LINE_1),
        anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
        motion: Some(MeshMotion::Ballistic {
            velocity: VectorSpread::Fixed {
                value: velocity * BATTLE_SCALE * BATTLE_RATE,
            },
            facing: MotionFacing::Tangent,
            acceleration: Vec3::ZERO,
            response: ParticleResponse::Free,
        }),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Defines the 16-frame SONIC_1 wave at the branch recipient.
///
/// The X/Z scale is `sin(age * 64) * scale >> 12` and the Y scale holds `0x2000`.
/// The wave turns by native `128` per frame and mixes toward black by `age * 0x100`.
fn sonic_wave(scale: u16) -> MeshRecipe {
    let samples: Vec<MeshSample> = (0..16_u32)
        .map(|age| {
            let width = (age as f32 * 64.0 * Angle::RADIANS_PER_UNIT).sin()
                * Q12(i32::from(scale)).to_f32();
            MeshSample {
                transform: Transform::from_rotation(Quat::from_rotation_y(
                    -(age as f32) * 128.0 * Angle::RADIANS_PER_UNIT,
                ))
                .with_scale(Vec3::new(width.max(0.001), 2.0, width.max(0.001))),
                display_mix: Vec4::new(0.0, 0.0, 0.0, Q12((age * 0x100) as i32).to_f32()),
                ..MeshSample::IDENTITY
            }
        })
        .collect();
    MeshRecipe {
        mesh: MeshAssetId(SONIC_1),
        anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Defines the eight-frame camera-facing FLASH_1 at the branch recipient.
///
/// The Q12 scale starts at `0x3000` and grows by `0x2000` after frames 0 and 1.
/// From frame 2 the color mixes toward black by `0x2a8` per frame.
fn strike_flash() -> MeshRecipe {
    let samples: Vec<MeshSample> = (0..8_u32)
        .map(|age| MeshSample {
            transform: Transform::from_scale(Vec3::splat(
                Q12((0x3000 + 0x2000 * age.min(2)) as i32).to_f32(),
            )),
            display_mix: Vec4::new(
                0.0,
                0.0,
                0.0,
                Q12((age.saturating_sub(1) * 0x2a8) as i32).to_f32(),
            ),
            ..MeshSample::IDENTITY
        })
        .collect();
    MeshRecipe {
        mesh: MeshAssetId(FLASH_1),
        anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
        motion: Some(MeshMotion::Camera),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Defines a 60-frame charge cylinder on the ground below the acting actor.
///
/// `width` is the X/Z scale from native Q12 `0x6000` or `0x7000`; `turn` is the
/// native yaw per frame. The Y scale grows by `(20 - age) * 100` Q12 units per
/// frame for 20 frames. RGB holds 128 through frame 51 and falls by 16 per frame.
fn cylinder(width: f32, turn: f32) -> MeshRecipe {
    let mut height = 0_u32;
    let samples: Vec<MeshSample> = (0..60_u32)
        .map(|age| {
            let sample = MeshSample {
                // Native yaw around the downward axis turns the opposite way around Bevy's Y.
                transform: Transform::from_rotation(Quat::from_rotation_y(
                    -(age as f32) * turn * Angle::RADIANS_PER_UNIT,
                ))
                .with_scale(Vec3::new(
                    width,
                    Q12((height) as i32).to_f32().max(0.001),
                    width,
                )),
                display_mix: color::keep(color::modulation(
                    0x80 - (age.saturating_sub(51) * 16) as i32,
                )),
                ..MeshSample::IDENTITY
            };
            if age < 20 {
                height += (20 - age) * 100;
            }
            sample
        })
        .collect();
    MeshRecipe {
        mesh: MeshAssetId(CYLINDER),
        texture: MeshTexture::Image(TextureAssetId(0)),
        anchor: SOURCE.ground(),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Defines smoke sprites that spread from `anchor` and slow down.
///
/// `radial` and `vertical` are native speeds per frame; native Y points down.
/// Speeds convert as `0.01 * 30` world units per second and lose a quarter each
/// frame. Q12 scales `0x1000..0x27ff` span `1.0..2.5`.
fn smoke(anchor: EffectAnchor, radial: f32, vertical: f32, count: u16) -> ParticleRecipe {
    ParticleRecipe {
        sprite: SpriteRecipe {
            anchor,
            scale: SpriteScale::UniformRange {
                min: Q12(0x1000).to_f32(),
                max: Q12(0x27ff).to_f32(),
            },
            assets: SpriteChoice::Fixed(SpriteAssetId(SMOKE)),
            ..SpriteRecipe::DEFAULT
        },
        count,
        distribution: ParticleDistribution::Radial(RadialBurst {
            radius: Vec2::ZERO,
            height: Vec2::ZERO,
            extent: 0.0,
            speed: Vec2::splat(radial * BATTLE_SCALE * BATTLE_RATE),
            vertical: Vec2::splat(-vertical * BATTLE_SCALE * BATTLE_RATE),
        }),
        velocity_scale: Vec3::splat(0.75),
        integrator: ParticleIntegrator::PositionFirst,
        ..ParticleRecipe::DEFAULT
    }
}

/// Defines the 40-frame charge FLASH_2 that follows attachment 6, 7 world units higher.
///
/// The Q12 scale starts at `0x6000`, keeps `192 / 256` per frame for ten frames
/// and `224 / 256` per frame from frame 32. The native view offset 200 moves it
/// 2 world units away from the camera.
fn charge_flash() -> MeshRecipe {
    let mut scale = 6.0;
    let samples: Vec<MeshSample> = (0..40_u32)
        .map(|age| {
            let sample = MeshSample {
                transform: Transform::from_xyz(0.0, 7.0, 0.0).with_scale(Vec3::splat(scale)),
                radial: 2.0,
                ..MeshSample::IDENTITY
            };
            if age < 10 {
                scale *= 192.0 / 256.0;
            } else if age > 31 {
                scale *= 224.0 / 256.0;
            }
            sample
        })
        .collect();
    MeshRecipe {
        mesh: MeshAssetId(FLASH_2),
        anchor: FLASH_POINT,
        motion: Some(MeshMotion::Camera),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Defines the 40-frame closing FLASH_2 that follows attachment 6, 7 world units lower.
///
/// The Q12 scale starts at `0x80`, grows by `(10 - age) * 20` per frame for ten
/// frames and by `(40 - age) * 200` per frame from frame 32, when the color
/// starts to mix toward black by `0x200` per frame.
fn closing_flash() -> MeshRecipe {
    let mut scale = 0x80;
    let samples: Vec<MeshSample> = (0..40_u32)
        .map(|age| {
            let sample = MeshSample {
                transform: Transform::from_xyz(0.0, -7.0, 0.0)
                    .with_scale(Vec3::splat(Q12(scale as i32).to_f32())),
                display_mix: Vec4::new(
                    0.0,
                    0.0,
                    0.0,
                    Q12(((age.saturating_sub(31) * 0x200).min(0x1000)) as i32).to_f32(),
                ),
                ..MeshSample::IDENTITY
            };
            if age < 10 {
                scale += (10 - age) * 20;
            } else if age > 31 {
                scale += (40 - age) * 200;
            }
            sample
        })
        .collect();
    MeshRecipe {
        mesh: MeshAssetId(FLASH_2),
        anchor: FLASH_POINT,
        motion: Some(MeshMotion::Camera),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Defines an eight-frame ray from the flash point with native camera-plane roll `roll`.
///
/// The ray's width scale is `sin(age * 256) * 0x7f00 >> 12` and its length scale
/// `0x2000`. LINE_3 rays advance their roll by `0x60` per frame of the flash age
/// `turn` and fade as their width shrinks. `height` places the ray above or
/// below attachment 6 in world units.
fn ray(mesh: usize, roll: i32, turn: u32, height: f32) -> MeshRecipe {
    let roll = roll + (turn * 0x60) as i32;
    let samples: Vec<MeshSample> = (0..8_u32)
        .map(|age| {
            let pulse = (age as f32 * 256.0 * Angle::RADIANS_PER_UNIT).sin();
            MeshSample {
                transform: Transform::from_xyz(0.0, height, 0.0)
                    .with_rotation(Quat::from_rotation_z(-Angle(roll).radians()))
                    .with_scale(Vec3::new(
                        (pulse * Q12(0x7f00).to_f32()).max(0.001),
                        2.0,
                        2.0,
                    )),
                display_mix: Vec4::new(
                    0.0,
                    0.0,
                    0.0,
                    if mesh == LINE_3 { 1.0 - pulse } else { 0.0 },
                ),
                radial: 2.0,
                ..MeshSample::IDENTITY
            }
        })
        .collect();
    MeshRecipe {
        mesh: MeshAssetId(mesh),
        anchor: FLASH_POINT,
        motion: Some(MeshMotion::Camera),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Defines a LIGHT_1 sprite locked 160 world units in front of the camera and 10 above its center.
///
/// The native camera-local point `(0, -1000, 16000)` converts at scale 0.01 with
/// Y up. The sprite rolls by native `32` per frame in the direction of `turn`,
/// which converts as `32 * TAU / 4096 * 30` radians per second. Its brightness
/// rises over 16 frames. It draws for the original emitter's 85 frames.
fn light(scale: f32, turn: f32) -> SpriteRecipe {
    SpriteRecipe {
        anchor: EffectAnchor::view(Vec3::new(0.0, 10.0, -160.0)),
        scale: SpriteScale::uniform(scale),
        playback: SpritePlayback::Hold {
            frame: SpriteChoice::Fixed(0),
            ticks: 85,
        },
        color: SpriteColor::Fade {
            from: Vec4::new(0.0, 0.0, 0.0, 1.0),
            to: Vec4::ONE,
            start: 0,
            end: 16,
        },
        rotation: SpriteRotation {
            phase: SpriteAngle::Fixed { angle: 0.0 },
            speed: angular_rate(turn * 32.0),
        },
        assets: SpriteChoice::Fixed(SpriteAssetId(LIGHT)),
        ..SpriteRecipe::DEFAULT
    }
}

/// Defines the 16-frame AIR_2 wave on the ground below the acting actor.
///
/// The X/Z scale is `sin(age * 64) * 0x7f00 >> 12`, the Y scale holds `0x2000`
/// and the wave turns by native `128` per frame.
fn air_wave() -> MeshRecipe {
    let samples: Vec<MeshSample> = (0..16_u32)
        .map(|age| {
            let width = (age as f32 * 64.0 * Angle::RADIANS_PER_UNIT).sin() * Q12(0x7f00).to_f32();
            MeshSample {
                transform: Transform::from_rotation(Quat::from_rotation_y(
                    -(age as f32) * 128.0 * Angle::RADIANS_PER_UNIT,
                ))
                .with_scale(Vec3::new(width.max(0.001), 2.0, width.max(0.001))),
                ..MeshSample::IDENTITY
            }
        })
        .collect();
    MeshRecipe {
        mesh: MeshAssetId(AIR_2),
        anchor: SOURCE.ground(),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Defines a stage color lease of `ticks` battle frames for the raw RGB bytes `tint`.
///
/// The stage fade starts at zero and rises to `0x1000` over ten frames: the
/// original adds `0x1000 * 0x10000 / 10` to a Q16 accumulator per frame, so
/// frame `a` has fade `(a * 0x1999999) >> 16`. Later strikes change only the
/// color, so `ramp` is false for them and the fade stays full.
fn stage_color(tint: [u8; 3], ramp: bool, ticks: u32) -> ArenaFadeRecipe {
    let samples: Vec<f32> = (0..ticks.max(1))
        .map(|age| {
            let fade = if ramp {
                (u64::from(age.min(10)) * 0x1999999) >> 16
            } else {
                0x1000
            };
            color::stage_weight(fade as i32)
        })
        .collect();
    ArenaFadeRecipe {
        samples: samples.into(),
        color: color::flat_rgb(IVec3::from_array(tint.map(i32::from))),
    }
}

/// Defines the 20-frame additive gray screen overlay.
///
/// The original draws the previous level before it computes the next one, so
/// frame `k` shows `v(k - 1)` with `v(-1) = 0` and
/// `v(j) = min(sin(j * 0x66) * 0x180 >> 12, 255)`. The angle stays below
/// `0x800`, so the level is never negative.
fn overlay() -> MeshRecipe {
    let mut level = 0;
    let samples: Vec<MeshSample> = (0..OVERLAY_TICKS)
        .map(|age| {
            let shown = level;
            level = TRIG.sin(Angle(age * 0x66)).mul(0x180).min(255);
            MeshSample {
                display_mix: Vec3::splat(color::flat(shown)).extend(1.0),
                ..MeshSample::IDENTITY
            }
        })
        .collect();
    MeshRecipe {
        mesh: MeshAssetId(OVERLAY),
        motion: Some(MeshMotion::Screen(ScreenOrigin::CENTER)),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Builds the LINE_4 streaks of the screen emitter's frame `birth`.
///
/// The emitter births `8 - (sin(birth * 14 + 0x400) * 8 >> 12)` streaks, 0
/// through 9. A streak starts at native camera-local
/// `(cos(a) * r >> 12, -1000 + (sin(a) * r >> 12), 14000)` for a random angle
/// `a` in `0..0x1000` and radius `r` in `500..1000`, draws twelve frames and
/// moves by native `(0, 80, -1200)` after each draw. Native camera-local
/// `(x, y, z)` (X right, Y down, Z forward) converts to the Bevy camera-local
/// `(x, -y, -z) * 0.01`.
///
/// The rotation is `Dir(0, 80, -1200) * Euler(-0x400, a + 0x400, 0)` with the
/// `Rx * Ry * Rz` builder; the direction basis has the columns
/// `t = normalize(d.z, 0, -d.x)`, `normalize(d x t)` and `d`. Its Bevy form
/// equals the native matrix because the sign changes of Y and Z cancel in
/// every nonzero entry. The Q12 scale is `(0x100, birth * 120 + 0x800, 0x400)`.
fn streaks(context: &mut EffectContext, birth: u32) -> Vec<MeshRecipe> {
    let count = 8 - TRIG.sin(Angle(birth as i32 * 14 + 0x400)).mul(8);
    let length = (80.0_f32 * 80.0 + 1200.0 * 1200.0).sqrt();
    let (down, forward) = (80.0 / length, -1200.0 / length);
    let direction = Quat::from_mat3(&Mat3::from_cols(
        Vec3::NEG_X,
        Vec3::new(0.0, -forward, down),
        Vec3::new(0.0, down, forward),
    ));
    let scale = Vec3::new(0x100 as f32, (birth * 120 + 0x800) as f32, 0x400 as f32) / 4096.0;
    (0..count.max(0))
        .map(|_| {
            let angle = context.random.random_range(0..0x1000);
            let radius = context.random.random_range(500..1000);
            let start = IVec3::new(
                TRIG.sin(Angle(angle + 0x400)).mul(radius),
                -1000 + (TRIG.sin(Angle(angle)).mul(radius)),
                14000,
            );
            let rotation = direction * euler_xyz(IVec3::new(-0x400, angle + 0x400, 0));
            let samples: Vec<MeshSample> = (0..12)
                .map(|draw| {
                    let native = start + IVec3::new(0, 80, -1200) * draw;
                    MeshSample {
                        transform: Transform::from_translation(world(native))
                            .with_rotation(rotation)
                            .with_scale(scale),
                        ..MeshSample::IDENTITY
                    }
                })
                .collect();
            MeshRecipe {
                mesh: MeshAssetId(LINE_4),
                motion: Some(MeshMotion::Eye),
                animation: MeshAnimation::Samples(samples.into()),
                ..MeshRecipe::DEFAULT
            }
        })
        .collect()
}
