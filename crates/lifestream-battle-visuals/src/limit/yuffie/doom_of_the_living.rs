//! Defines Doom of the Living's fifteen strikes, blood bursts and ground flashes.
//!
//! [`DoomOfTheLiving`] runs a timeline for the whole invocation. Each strike
//! places the acting actor beside the recipient of its result occurrence and
//! draws a trail behind her, as Bloodfest does. Each result reveals its
//! occurrence with a blood splash, thirty blood drops, a ground flash and a
//! one-frame raw grey `128` additive screen overlay. Its sounds play at native
//! `(0, 0, s)` from the world origin, where `s` is the last drop's speed: the
//! drop births overwrite the sound position. The arena turns dark blue. The actor stream owns Yuffie's
//! motion and her return to the formation at age 184.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Mixes the arena toward raw RGB `(0, 0, 64)` over ten frames. |
//! | [`STRIKES`] launch | Places the acting actor beside occurrence `n`'s recipient and starts her trail on the next frame. |
//! | [`STRIKES`] result | Reveals occurrence `n` and starts common impact `0x23` at Q12 scale `0xc00` on its recipient, its splash, drops, ground flash, screen flash and sounds `341` and `322`. |
//! | 170 | Returns the arena to its colors over ten frames and ends the effect. |
//!
//! Strike placement and trails follow [`super::bloodfest`]. The last placement
//! holds until age 184.
//!
//! # Result visuals
//!
//! - The splash plays one of `CHI_1`, `CHI_3` and `CHI_4`, chosen at random,
//!   for eight groups at Q12 scale `0x3000` on the recipient's attachment
//!   point.
//! - Each of the 30 drops holds a random `CHI_2` group for eight frames at Q12
//!   scale `0x2000`. It moves along native local Z at a random speed of
//!   `200..=399` per frame, turned by a random native pitch and yaw. Its raw
//!   grey is `128 - 16 * age`; the sprite path doubles values below `128` and
//!   draws `128` as `255`.
//! - The ground flash draws `HIKARI` and then `HIT` at descriptor multiplier
//!   `50` for ten frames on the recipient's attachment point. On frame `a`,
//!   with `s = sin(a * 0x66)` in Q12, the native yaw is `a * 512`, the Q12 X/Z
//!   scale is `s * 0x7f00 >> 12` and the Q12 Y scale is `0x1800 - s`. A black
//!   tint sets the control byte to `255 - a * 0x199 / 16`.
//!
//! Native `(x, y, z)` converts to Bevy `(x, -y, -z) * 0.01`; native speed per
//! frame converts to Bevy units per second by `* 0.01 * 15`. Native Y points
//! down, so a positive native yaw is a negative Bevy Y rotation.
//!
//! # Differences from the original
//!
//! - The trail sections differ from the original as described for Bloodfest.

use super::bloodfest::{place, splash, tint, trail, STRIKES};
use lifestream_battle::authoring::color;
use lifestream_fixed::Angle;

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};

use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, QuadSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        ActorVisual, ArenaFadeRecipe, ArenaTarget, EffectAnchor, EffectOperation, FrameHeading,
        FrameRecipe, FrameSlot, MeshAnimation, MeshAssetId, MeshMotion, MeshRecipe, MeshSample,
        ParticleDistribution, ParticleRecipe, PointSelection, ScreenOrigin, SoundRecipe,
        SoundVoice, SpriteAssetId, SpriteChoice, SpriteColor, SpritePlayback, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::{borrow::Cow, sync::Arc};

/// Declares the ground flash meshes, the blood banks and the dispatch entry.
pub(crate) static DOOM_OF_THE_LIVING: EffectScript = EffectScript {
    name: "doom-of-the-living",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            // Native descriptor multiplier 50 precedes world-unit conversion.
            scale: 50.0,
            // The installed HIT geometry lies in the battle root.
            geometry_directory: Some("ff7/data/battle"),
            ..MeshSource::new(
                HIT,
                "ff7/data/battle/limit2/hitumetu/hit.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 50.0,
            ..MeshSource::new(
                HIKARI,
                "ff7/data/battle/limit2/hitumetu/hikari.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Sprite(SpriteSource::new(
            CHI_1,
            "ff7/data/battle/limit2/hitumetu/chi_1.s",
            SpriteTextures::Single("ff7/data/battle/limit2/hitumetu/chi_1.tex"),
            SpriteFrames::Range { start: 0, end: 8 },
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            CHI_2,
            "ff7/data/battle/chi_2.s",
            SpriteTextures::Single("ff7/data/battle/chi_2.tex"),
            SpriteFrames::Range { start: 0, end: 3 },
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            CHI_3,
            "ff7/data/battle/chi_3.s",
            SpriteTextures::Single("ff7/data/battle/chi_3.tex"),
            SpriteFrames::Range { start: 0, end: 8 },
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            CHI_4,
            "ff7/data/battle/chi_4.s",
            SpriteTextures::Single("ff7/data/battle/chi_4.tex"),
            SpriteFrames::Range { start: 0, end: 8 },
            EffectBlend::Additive,
        )),
        EffectAsset::Quad(QuadSource::viewport(
            MeshAssetId(OVERLAY),
            EffectBlend::Additive,
        )),
    ],
    entries: &EffectScriptEntry::start(&DoomOfTheLiving),
};

/// Places the acting actor for each strike and reveals each result occurrence.
///
/// Action bindings must supply one result occurrence for each strike.
#[derive(Clone, Copy)]
struct DoomOfTheLiving;

/// Identifies the `HIT` ground mesh.
const HIT: usize = 0;

/// Identifies the `HIKARI` ground mesh.
const HIKARI: usize = 1;

/// Identifies the `CHI_1` splash bank.
const CHI_1: usize = 2;

/// Identifies the three-group `CHI_2` drop bank.
const CHI_2: usize = 3;

/// Identifies the `CHI_3` splash bank.
const CHI_3: usize = 4;

/// Identifies the `CHI_4` splash bank.
const CHI_4: usize = 5;

/// Identifies the screen overlay quad.
const OVERLAY: usize = 2;

/// Identifies the world-axis frame at the world origin that places the result sounds.
const ORIGIN: usize = 7;

/// Lists the splash banks chosen at random.
const SPLASHES: [SpriteAssetId; 3] = [
    SpriteAssetId(CHI_1),
    SpriteAssetId(CHI_3),
    SpriteAssetId(CHI_4),
];

/// Defines the age at which the actor stream returns the acting actor to the formation.
const FORMATION_AGE: u32 = 184;

/// Defines the age that ends the effect and starts the arena's return.
const RETURN_AGE: u32 = 170;

/// Defines the dark blue arena tint: raw RGB `(0, 0, 64)`.
const TINT: Vec3 = color::flat_rgb(IVec3::new(0, 0, 64));

/// Defines the drop lifetime in battle frames.
const DROP_TICKS: usize = 8;

/// Lists the drop colors: raw grey `128 - 16 * age`.
const DROP_COLORS: [Vec4; DROP_TICKS] = drop_colors();

/// Builds the drop color list.
const fn drop_colors() -> [Vec4; DROP_TICKS] {
    let mut colors = [Vec4::ONE; DROP_TICKS];
    let mut age = 1;
    while age < DROP_TICKS {
        let level = color::modulation((128 - 16 * age) as i32);
        colors[age] = Vec4::new(level, level, level, 1.0);
        age += 1;
    }
    colors
}

/// Returns the ground flash sample on frame `age`.
fn flash(age: u16) -> MeshSample {
    // The black tint's control word is `age * 0x199`.
    let control = color::inverse_level(i32::from(age) * 0x199);
    let age = f32::from(age);
    // Q12 sine of native angle age * 0x66.
    let sine = (age * 102.0 * Angle::RADIANS_PER_UNIT).sin() * 4096.0;
    let width = sine * 32512.0 / 4096.0 / 4096.0;
    let height = (6144.0 - sine) / 4096.0;
    MeshSample {
        transform: Transform {
            // Native Y points down: native yaw age * 512 turns the opposite way around Bevy Y.
            rotation: Quat::from_rotation_y(-age * 512.0 * Angle::RADIANS_PER_UNIT),
            scale: Vec3::new(width, height, width),
            ..Transform::IDENTITY
        },
        display_mix: color::keep(control),
        ..MeshSample::IDENTITY
    }
}

impl DoomOfTheLiving {
    /// Starts the result visuals of occurrence `index`.
    fn impact(context: &mut EffectContext, index: usize) -> Result<()> {
        let mut branch = context.branch(Some(index), 0);
        branch.start(EffectOperation::RevealRecipient)?;
        // Native Q12 multiplier 0xc00 draws the row at three quarters of its table size.
        branch.start(EffectOperation::ActorVisual(ActorVisual::recipient_impact(
            0x23, 0xc00,
        )))?;
        // Native Q12 scale 0x3000.
        branch.start(EffectOperation::Sprite(splash(
            SpriteChoice::Random(&SPLASHES),
            12288.0,
        )))?;
        let mut drop = splash(SpriteChoice::Fixed(SpriteAssetId(CHI_2)), 8192.0);
        drop.playback = SpritePlayback::Hold {
            frame: SpriteChoice::Random(&[0, 1, 2]),
            ticks: DROP_TICKS as u16,
        };
        drop.color = SpriteColor::Steps(&DROP_COLORS);
        let mut speed = 0;
        for _ in 0..30 {
            speed = context.random.random_range(200..400);
            let pitch = context.random.random_range(0..0x1000) as f32 * Angle::RADIANS_PER_UNIT;
            let yaw = context.random.random_range(0..0x1000) as f32 * Angle::RADIANS_PER_UNIT;
            // Native local Z is Bevy -Z, turned by the native pitch and yaw; speed per
            // frame converts by 0.01 * 15.
            let velocity = Quat::from_euler(EulerRot::YXZ, -yaw, pitch, 0.0)
                * Vec3::NEG_Z
                * speed as f32
                * 0.15;
            context
                .branch(Some(index), 0)
                .start(EffectOperation::ParticleBurst(ParticleRecipe {
                    sprite: drop.clone(),
                    distribution: ParticleDistribution::Independent {
                        position: VectorSpread::Fixed { value: Vec3::ZERO },
                        velocity: VectorSpread::Fixed { value: velocity },
                    },
                    ..ParticleRecipe::DEFAULT
                }))?;
        }
        let mut branch = context.branch(Some(index), 0);
        let samples: Vec<_> = (0..10).map(flash).collect();
        for mesh in [HIKARI, HIT] {
            branch.start(EffectOperation::Mesh(MeshRecipe {
                mesh: MeshAssetId(mesh),
                anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                animation: MeshAnimation::Samples(samples.clone().into()),
                ..MeshRecipe::DEFAULT
            }))?;
        }
        let mut effect = context.branch(None, 0);
        // The result frame draws an untextured raw grey 128 overlay.
        effect.start(EffectOperation::Mesh(MeshRecipe {
            mesh: MeshAssetId(OVERLAY),
            motion: Some(MeshMotion::Screen(ScreenOrigin::CENTER)),
            animation: MeshAnimation::Samples(Arc::from([MeshSample {
                display_mix: Vec3::splat(color::flat(128)).extend(1.0),
                ..MeshSample::IDENTITY
            }])),
            ..MeshRecipe::DEFAULT
        }))?;
        // The drop births leave the last drop's native local (0, 0, speed) in the sound
        // position, which pans the sounds; native Z is Bevy -Z at 0.01 from the world origin.
        effect.start(EffectOperation::CaptureFrame(FrameRecipe {
            slot: FrameSlot(ORIGIN),
            origin: EffectAnchor::INVOCATION,
            axes: Vec3::ZERO,
            heading: FrameHeading::Direction(Vec3::Z),
            offset: Vec3::ZERO,
            reach: None,
            floor: false,
        }))?;
        let position =
            EffectAnchor::frame(ORIGIN, Vec3::new(0.0, 0.0, -(speed as f32) * BATTLE_SCALE));
        for sound in [341, 322] {
            effect.start(EffectOperation::Sound {
                voice: SoundVoice::Group,
                recipe: SoundRecipe::at(sound, position.clone()),
            })?;
        }
        Ok(())
    }
}

impl EffectBehavior for DoomOfTheLiving {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            context.branch(None, 0).start(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(
                        (0..RETURN_AGE + 10)
                            .map(|age| tint(age, RETURN_AGE))
                            .collect(),
                    ),
                    color: TINT,
                },
                target: ArenaTarget::Mix,
            })?;
        }
        for (index, strike) in STRIKES.iter().enumerate() {
            if index >= context.recipients {
                break;
            }
            let last = index + 1 == STRIKES.len();
            if age == strike.launch {
                let until = if last { FORMATION_AGE } else { strike.next };
                // Strike gaps stay below 40 frames, so the conversion is exact.
                place(context, index, (until - strike.launch) as u16)?;
            }
            // The trail samples from the frame after the launch until the frame before the next launch.
            if age == strike.launch + 1 {
                trail(context, (strike.next - strike.launch - 1) as u16)?;
            }
            if age == strike.result {
                Self::impact(context, index)?;
            }
        }
        Ok(Flow::until(age >= RETURN_AGE))
    }
}
