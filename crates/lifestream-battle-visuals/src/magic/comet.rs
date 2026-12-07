//! Defines Comet and Comet2, whose meteors fall from behind the source onto the ground.
//!
//! A meteor draws the `COMET_2` flame and the spinning `COMET_1` rock while it
//! moves in equal native steps toward a ground point. The impact grows the
//! `EXP_1` and `SONIC_1` meshes, throws `STONE_1` and `STONE_2` stones that
//! bounce twice and fade, and starts `BOMB_A` explosions around the point.
//! On each frame a meteor births three red and yellow dots that move toward
//! its flight line, and the stage shadow mesh `KAGE.DAT` draws on the ground
//! below it. The arena darkens to weight `0x800` while the meteors fall
//! and returns after the last stone fades.
//!
//! # Comet timeline
//!
//! Every recipient runs a branch from age 0; the impact point is the ground
//! below the recipient's first attachment.
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Darkens the arena over four frames. |
//! | 4 | Starts the meteor for 15 frames 2000 native units behind the source and native 5000 high; plays sounds `0x4c` and `0x4d`. |
//! | 19 | Starts the impact for 25 frames and ten stones; raises the white screen overlay for a frame; reveals the result. |
//! | 20 | Lowers the screen overlay over eight frames. |
//! | 19..=38 | Starts an explosion for eight frames at native X/Z `[-1000, 999]` and height `0..=999`. |
//! | 39.. | Returns after the last stone fades; explosions continue. |
//!
//! # Comet2 timeline
//!
//! The impact points are random ground points within native `[-3000, 2999]`
//! of the recipients' center.
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Darkens the arena over eight frames; plays sounds `0x94` and `0x19c`. |
//! | 8, 18, .., 58 | Starts a meteor for 10 frames 3000 native units behind the source and native 6000 high. |
//! | Meteor + 9 | Starts the impact for 20 frames and five stones. |
//! | Meteor + 10..=24 | Starts an explosion for eight frames at native X/Z `[-1280, 1279]` and height `0..=1279`. |
//! | 28, 36, .., 68 | Reveals the next recipient's result; age 68 reveals every remaining result. |
//!
//! Recipients bind in resolution order, which is the queued result order that
//! the original reveal cursor walks.
//! | 68.. | Returns after the last stone fades. |
//!
//! # Differences
//!
//! - The dots' random green byte changes once per battle frame; the original
//!   samples it on every draw, also while paused (a randomness detail).
//! - The `COMET_1` spin and the `COMET_2` texture offset continue across meteors
//!   and casts. Lifestream starts both from zero for each meteor.
//! - The stones start with undefined rotations. Lifestream selects random rotations.

use crate::native::{native_vec, velocity_vec, world_vec};
use lifestream_battle::authoring::color;
use lifestream_battle::authoring::recipe::{RampTop, StageRamp};
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, Timeline},
    recipe::{
        ArenaFadeRecipe, ArenaTarget, EffectAnchor, EffectOperation, MeshAnimation, MeshAssetId,
        MeshRecipe, MeshSample, OverlayRamp, ParticleDistribution, ParticleRecipe, PointMotion,
        PointParticle, PointRecipe, PointSelection, PointShape, SoundPlacement, SoundRecipe,
        SoundVoice, SpriteAssetId, SpriteChoice, SpriteRecipe, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};
use lifestream_render::model::ModelDepth;

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::{rngs::SmallRng, RngExt};
use std::{borrow::Cow, num::NonZeroU8, sync::Arc};

/// Declares the Comet meshes, the explosion bank and the dispatch entry.
pub(crate) static COMET: EffectScript = EffectScript {
    name: "comet",
    assets: &assets(
        "ff7/data/battle/magic/comet/comet_1.rsd",
        "ff7/data/battle/magic/comet/comet_2.rsd",
        "ff7/data/battle/magic/comet/exp_1.rsd",
        "ff7/data/battle/magic/comet/sonic_1.rsd",
        "ff7/data/battle/magic/comet/stone_1.rsd",
        "ff7/data/battle/magic/comet/stone_2.rsd",
        "ff7/data/battle/magic/comet/bomb_a.s",
        "ff7/data/battle/magic/comet/bomb_a.tex",
    ),
    entries: &EffectScriptEntry::start(&COMET_START),
};

/// Declares the Comet2 meshes, the explosion bank and the dispatch entry.
pub(crate) static COMET2: EffectScript = EffectScript {
    name: "cometeo",
    assets: &assets(
        "ff7/data/battle/magic/cometeo/comet_1.rsd",
        "ff7/data/battle/magic/cometeo/comet_2.rsd",
        "ff7/data/battle/magic/cometeo/exp_1.rsd",
        "ff7/data/battle/magic/cometeo/sonic_1.rsd",
        "ff7/data/battle/magic/cometeo/stone_1.rsd",
        "ff7/data/battle/magic/cometeo/stone_2.rsd",
        "ff7/data/battle/magic/cometeo/bomb_a.s",
        "ff7/data/battle/magic/cometeo/bomb_a.tex",
    ),
    entries: &EffectScriptEntry::start(&COMET2_START),
};

/// Declares the meshes in [`MeshAssetId`] order, the explosion bank and the stage shadow mesh.
///
/// Every mesh descriptor has multiplier 100. `COMET_1` and the bouncing
/// stones draw opaque; the other meshes and the fading stones draw additively.
/// Packed palette `0x7908 >> 6 = 484` selects explosion row 0 above texture origin 484.
#[allow(clippy::too_many_arguments)]
const fn assets(
    rock: &'static str,
    flame: &'static str,
    explosion: &'static str,
    wave: &'static str,
    stone: &'static str,
    stone_alternate: &'static str,
    table: &'static str,
    texture: &'static str,
) -> [EffectAsset; 10] {
    [
        opaque(ROCK.0, rock),
        additive(FLAME.0, flame),
        additive(EXPLOSION.0, explosion),
        additive(WAVE.0, wave),
        opaque(STONES[0].0, stone),
        opaque(STONES[1].0, stone_alternate),
        additive(FADING_STONES[0].0, stone),
        additive(FADING_STONES[1].0, stone_alternate),
        EffectAsset::Sprite(SpriteSource {
            palette: 0,
            ..SpriteSource::new(
                BOMB.0,
                table,
                SpriteTextures::Single(texture),
                SpriteFrames::Indices(&[0, 1, 2, 3, 4, 5, 6, 7]),
                EffectBlend::Additive,
            )
        }),
        EffectAsset::Shadow(SHADOW),
    ]
}

/// Declares an additive mesh with descriptor multiplier 100.
const fn additive(asset: usize, descriptor: &'static str) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale: 100.0,
        ..MeshSource::new(asset, descriptor, MeshBlend::Fixed(EffectBlend::Additive))
    })
}

/// Declares an unblended mesh with descriptor multiplier 100.
const fn opaque(asset: usize, descriptor: &'static str) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale: 100.0,
        depth: ModelDepth::Automatic,
        ..MeshSource::new(asset, descriptor, MeshBlend::Fixed(EffectBlend::Opaque))
    })
}

/// Supplies the state cloned at each Comet invocation.
static COMET_START: Comet = Comet {
    pending: Timeline::new(),
};

/// Supplies the state cloned at each Comet2 invocation.
static COMET2_START: Comet2 = Comet2 {
    pending: Timeline::new(),
    reference: Vec3::ZERO,
    impacts: Vec::new(),
    revealed: 0,
};

/// Plays a meteor at each recipient and reveals each result at age 19.
#[derive(Clone)]
struct Comet {
    /// Stone births by invocation age and recipient branch.
    pending: Timeline,
}

/// Plays six meteors around the recipients and reveals the results from age 28.
///
/// Action bindings must supply at least one recipient with an attachment.
#[derive(Clone)]
struct Comet2 {
    /// Impact, stone and explosion births by invocation age.
    pending: Timeline,
    /// Ground point below the first recipient in Bevy world units, captured on age 0.
    reference: Vec3,
    /// Meteor impact ground points in Bevy world units, selected on age 0.
    impacts: Vec<Vec3>,
    /// Number of revealed recipients.
    revealed: usize,
}

/// Defines the `COMET_1` rock mesh.
const ROCK: MeshAssetId = MeshAssetId(0);

/// Defines the `COMET_2` flame mesh.
const FLAME: MeshAssetId = MeshAssetId(1);

/// Defines the `EXP_1` impact mesh.
const EXPLOSION: MeshAssetId = MeshAssetId(2);

/// Defines the `SONIC_1` impact mesh.
const WAVE: MeshAssetId = MeshAssetId(3);

/// Lists the unblended stone meshes.
const STONES: [MeshAssetId; 2] = [MeshAssetId(4), MeshAssetId(5)];

/// Lists the additive stone meshes that fade after the second bounce.
const FADING_STONES: [MeshAssetId; 2] = [MeshAssetId(6), MeshAssetId(7)];

/// Defines the explosion sprite bank.
const BOMB: SpriteAssetId = SpriteAssetId(0);

/// Defines the stage shadow mesh below each meteor.
const SHADOW: MeshAssetId = MeshAssetId(8);

/// Defines the frames a stone fades after its second bounce.
const FADE_TICKS: i32 = 8;

/// Limits a stone's simulated lifetime in battle frames.
const STONE_LIMIT: usize = 256;

/// Defines a meteor flight in native rules.
struct Flight {
    /// Native distance behind the source, against its facing.
    reach: f32,
    /// Native height above the ground.
    height: f32,
    /// Native distance that moves the start back along the flight.
    back: f32,
    /// Number of steps to the impact point and number of drawn frames.
    steps: usize,
}

/// Builds the meteor meshes from the source toward `impact`, relative to `reference`.
///
/// The start is `flight.reach` native units behind the source and
/// `flight.height` above the ground, moved back by `flight.back` along the
/// velocity `(impact - start) / steps`. The meteor moves after each draw.
/// The rock adds native Euler angles `(0x80, 0x100, 0x180)` per frame; the
/// flame offsets its texture U by 0.5 on every second frame. Both have Q12 scale `0xa00`.
/// The stage shadow mesh draws after both at the meteor's X/Z on the ground,
/// without rotation, at Q12 scale `0x1000`, black with vertex alpha `0x60` and an opaque center.
/// Also returns the meteor's translation from `reference` and its rotation for each frame.
fn meteor(
    context: &EffectContext,
    flight: &Flight,
    reference: Vec3,
    impact: Vec3,
) -> Result<([EffectOperation; 3], Vec<(Vec3, Quat)>)> {
    let source = context
        .source
        .as_ref()
        .context("comet requires the source attachment")?;
    // The native offset is (sin yaw, 0, cos yaw). Bevy negates Z and reverses the yaw, so
    // the source rotation applied to negative Z gives it. A party member facing the
    // enemies therefore starts the meteor behind itself.
    let backward =
        ((source.rotation * Vec3::NEG_Z) * Vec3::new(1.0, 0.0, 1.0)).normalize_or(Vec3::NEG_Z);
    let start = Vec3::new(source.position.x, 0.0, source.position.z)
        + backward * flight.reach * BATTLE_SCALE
        + Vec3::Y * flight.height * BATTLE_SCALE;
    let velocity = (impact - start) / flight.steps as f32;
    let start = start - velocity.normalize_or_zero() * flight.back * BATTLE_SCALE;
    // The orientation points mesh-local negative Z along the negated velocity.
    let facing = Transform::IDENTITY
        .looking_to(-velocity.normalize_or(Vec3::NEG_Y), Vec3::Y)
        .rotation;
    let scale = Vec3::splat(Q12(0xa00).to_f32());
    let mut rock = Vec::with_capacity(flight.steps);
    let mut flame = Vec::with_capacity(flight.steps);
    let mut poses = Vec::with_capacity(flight.steps);
    let mut shadow = Vec::with_capacity(flight.steps);
    for age in 0..flight.steps {
        let translation = start + velocity * age as f32 - reference;
        poses.push((translation, facing));
        flame.push(MeshSample {
            transform: Transform {
                translation,
                rotation: facing,
                scale,
            },
            texture_offset: Vec2::new(if age % 2 == 0 { 0.0 } else { 0.5 }, 0.0),
            ..MeshSample::IDENTITY
        });
        rock.push(MeshSample {
            transform: Transform {
                translation,
                rotation: facing * euler_yxz(IVec3::new(0x80, 0x100, 0x180) * age as i32),
                scale,
            },
            ..MeshSample::IDENTITY
        });
        // The anchor lies on the ground at native Y zero. The stage draws 10
        // native units lower, so the shadow passes the depth test.
        shadow.push(MeshSample {
            transform: Transform::from_translation(translation * Vec3::new(1.0, 0.0, 1.0)),
            ..MeshSample::IDENTITY
        });
    }
    Ok((
        [
            MeshRecipe {
                mesh: FLAME,
                anchor: ground(),
                animation: MeshAnimation::Samples(flame.into()),
                ..MeshRecipe::DEFAULT
            },
            MeshRecipe {
                mesh: ROCK,
                anchor: ground(),
                animation: MeshAnimation::Samples(rock.into()),
                ..MeshRecipe::DEFAULT
            },
            MeshRecipe {
                mesh: SHADOW,
                anchor: ground(),
                animation: MeshAnimation::Samples(shadow.into()),
                ..MeshRecipe::DEFAULT
            },
        ]
        .map(EffectOperation::Mesh),
        poses,
    ))
}

/// Samples the three points that a meteor emits on a frame.
///
/// Point `i` starts at native meteor-local `(sin a * 1000 >> 12, cos a * 1000 >> 12,
/// random(1000))` with `a = i * 0x1000 / 3 + random(1365)` (`0x1000` per turn),
/// under the meteor's rotation and Q12 scale `0xa00` at `translation`. Its native
/// velocity per frame is `trunc(-c / 6)` for each component `c` of the same
/// offset with local Z zero, rotated and scaled. The points move on their
/// first six frames and draw eight frames as additive one-window-pixel dots
/// (half a logical pixel) of raw red 255 and a random green byte per frame.
/// Native `(x, y, z)` converts to Bevy `(x, -y, -z) * 0.01`.
fn meteor_points(random: &mut SmallRng, translation: Vec3, rotation: Quat) -> EffectOperation {
    let scale = Q12(0xa00).to_f32();
    let points = (0..3)
        .map(|sample: i32| {
            let angle = Q12::ratio(sample, 3).0 + random.random_range(0..1365);
            let radians = Angle(angle).radians();
            let x = (radians.sin() * 4096.0).trunc() * 1000.0 / 4096.0;
            let y = (radians.cos() * 4096.0).trunc() * 1000.0 / 4096.0;
            let local = Vec3::new(x.floor(), y.floor(), random.random_range(0..1000) as f32);
            let position = translation + rotation * (world_vec(local) * scale);
            // The velocity truncates in native axes.
            let turned = rotation * (world_vec(Vec3::new(local.x, local.y, 0.0)) * scale);
            let native = native_vec(turned);
            let velocity = velocity_vec((-native / 6.0).trunc());
            let colors = (0..8)
                .map(|_| color::flat_rgb(IVec3::new(0xff, random.random_range(0..256), 0)))
                .collect::<Vec<_>>();
            PointParticle {
                position,
                velocity,
                colors: colors.into(),
            }
        })
        .collect::<Vec<_>>();
    EffectOperation::Points(PointRecipe {
        shape: PointShape::Corner(0.5),
        motion: PointMotion {
            moves: 6,
            ..PointMotion::DEFAULT
        },
        ..PointRecipe::new(ground(), points.into())
    })
}

/// Selects the ground below the branch recipient's first attachment.
const fn ground() -> EffectAnchor {
    EffectAnchor::recipient(PointSelection::Attachment(0)).ground()
}

/// Builds the impact meshes at `offset` from the branch anchor.
///
/// The Q12 scale is `base + age * growth / scale_ticks`. On ages 0..=9 the
/// meshes mix toward white with weight `1 - age / 10`; afterward they mix
/// toward black with weight `(age - 10) / (ticks - 10)`.
fn impact(
    offset: Vec3,
    ticks: i32,
    base: i32,
    growth: i32,
    scale_ticks: i32,
) -> [EffectOperation; 2] {
    let samples = (0..ticks)
        .map(|age| MeshSample {
            transform: Transform {
                translation: offset,
                rotation: Quat::IDENTITY,
                scale: Vec3::splat(Q12(base + age * growth / scale_ticks).to_f32()),
            },
            display_mix: if age < 10 {
                Vec4::new(1.0, 1.0, 1.0, Q12(0x1000 - Q12::ratio(age, 10).0).to_f32())
            } else {
                Vec4::new(0.0, 0.0, 0.0, Q12::ratio(age - 10, ticks - 10).to_f32())
            },
            ..MeshSample::IDENTITY
        })
        .collect::<Vec<_>>();
    let samples: Arc<[MeshSample]> = samples.into();
    [EXPLOSION, WAVE].map(|mesh| {
        EffectOperation::Mesh(MeshRecipe {
            mesh,
            anchor: ground(),
            animation: MeshAnimation::Samples(samples.clone()),
            ..MeshRecipe::DEFAULT
        })
    })
}

/// Builds a stone at `offset` from the branch anchor as a bouncing and a fading clip.
///
/// Returns the bouncing clip and the fading clip with its delay in battle
/// frames. Native X/Z velocity is `[-250, 249]`, Y velocity `-499..=-300` and
/// gravity adds 50 per frame. Crossing the ground reflects Y, quarters the Y
/// velocity, halves the X/Z velocity and logically halves the unsigned angular
/// steps `[-32, 31]`. After the second bounce the additive stone mixes toward
/// black with weight `age / 8` for eight frames. Rotation bytes shift left by 4
/// into native angles.
fn stone(
    random: &mut SmallRng,
    offset: Vec3,
    max_scale: i32,
) -> (EffectOperation, Option<(u32, EffectOperation)>) {
    let mut position = IVec3::ZERO;
    let mut velocity = IVec3::new(
        random.random_range(-250..250),
        -random.random_range(300..500),
        random.random_range(-250..250),
    );
    let mut steps = [(); 3].map(|_| random.random_range(0..64u8).wrapping_sub(32));
    let mut angles = [(); 3].map(|_| random.random_range(0..=u8::MAX));
    let scale = Vec3::splat(Q12(random.random_range(0x200..max_scale)).to_f32());
    let variant = random.random_range(0..2usize);
    let mut bounces = 0;
    let mut fade = 0;
    let mut bouncing = Vec::new();
    let mut fading = Vec::new();
    for _ in 0..STONE_LIMIT {
        let sample = MeshSample {
            transform: Transform {
                translation: offset + world_vec(position.as_vec3()),
                rotation: euler_yxz(IVec3::from_array(angles.map(|angle| i32::from(angle) << 4))),
                scale,
            },
            ..MeshSample::IDENTITY
        };
        if bounces < 2 {
            bouncing.push(sample);
        } else {
            fading.push(MeshSample {
                display_mix: Vec4::new(0.0, 0.0, 0.0, Q12::ratio(fade, FADE_TICKS).to_f32()),
                ..sample
            });
            fade += 1;
            if fade >= FADE_TICKS {
                break;
            }
        }
        position += velocity;
        velocity.y += 50;
        if position.y > 0 {
            position.y = -position.y;
            velocity.y = -velocity.y / 4;
            velocity.x >>= 1;
            velocity.z >>= 1;
            steps = steps.map(|step| step >> 1);
            bounces += 1;
        }
        for (angle, step) in angles.iter_mut().zip(steps) {
            *angle = angle.wrapping_add(step);
        }
    }
    let delay = bouncing.len() as u32;
    let first = EffectOperation::Mesh(MeshRecipe {
        mesh: STONES[variant],
        anchor: ground(),
        animation: MeshAnimation::Samples(bouncing.into()),
        ..MeshRecipe::DEFAULT
    });
    let second = (!fading.is_empty()).then(|| {
        (
            delay,
            EffectOperation::Mesh(MeshRecipe {
                mesh: FADING_STONES[variant],
                anchor: ground(),
                animation: MeshAnimation::Samples(fading.into()),
                ..MeshRecipe::DEFAULT
            }),
        )
    });
    (first, second)
}

/// Builds an explosion at `offset` from the branch anchor within native X/Z
/// `[-spread, spread - 1]` and height `0..spread` at Q12 `scale`.
fn bomb(offset: Vec3, spread: f32, scale: i32) -> EffectOperation {
    let spread = spread * BATTLE_SCALE;
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            assets: SpriteChoice::Fixed(BOMB),
            palettes: SpriteChoice::Fixed(0),
            anchor: ground(),
            scale: SpriteScale::uniform(Q12(scale).to_f32()),
            ..SpriteRecipe::DEFAULT
        },
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::BoxRange {
                min: offset + Vec3::new(-spread, 0.0, -spread),
                max: offset + Vec3::new(spread, spread, spread),
            },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        ..ParticleRecipe::DEFAULT
    })
}

/// Builds an arena fade toward black that rises over `rise` frames to Q12
/// `0x800`, holds through `hold` and falls over four frames.
///
/// `rise` divides `0x800`, so the Q16 rise step is exact.
fn darkening(rise: u32, hold: u32) -> EffectOperation {
    EffectOperation::ArenaFade {
        recipe: ArenaFadeRecipe {
            samples: Cow::Owned(
                StageRamp::q16(0x800, rise, hold, 4, RampTop::Peak).weights(hold + 4),
            ),
            color: Vec3::ZERO,
        },
        target: ArenaTarget::Mix,
    }
}

/// Defines the Comet meteor flight.
const COMET_FLIGHT: Flight = Flight {
    reach: 2000.0,
    height: 5000.0,
    back: 300.0,
    steps: 15,
};

/// Defines the Comet2 meteor flight.
const COMET2_FLIGHT: Flight = Flight {
    reach: 3000.0,
    height: 6000.0,
    back: 500.0,
    steps: 10,
};

/// Defines the Comet age that starts the meteors.
const COMET_METEOR_AGE: u32 = 4;

/// Defines the Comet age that starts the impacts and reveals the results.
const COMET_IMPACT_AGE: u32 = 19;

/// Defines the Comet age on which the root flow returns.
const COMET_RETURN_AGE: u32 = 39;

/// Queues the impact stones at `offset` from the branch anchor and returns the age after the last one ends.
///
/// `birth` holds the invocation age and the recipient branch of the stones;
/// their fading clips start after the second bounce.
fn queue_stones(
    pending: &mut Timeline,
    random: &mut SmallRng,
    birth: (u32, usize),
    offset: Vec3,
    count: usize,
    max_scale: i32,
) -> u32 {
    let (age, recipient) = birth;
    let mut last = age;
    for _ in 0..count {
        let (first, second) = stone(random, offset, max_scale);
        pending.at(age, Some(recipient), first);
        if let Some((delay, operation)) = second {
            last = last.max(age + delay + FADE_TICKS as u32);
            pending.at(age + delay, Some(recipient), operation);
        }
    }
    last
}

impl EffectBehavior for Comet {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            // Explosions born on age 38 draw through age 45.
            let mut last = COMET_RETURN_AGE + 7;
            for recipient in 0..context.recipients {
                let end = queue_stones(
                    &mut self.pending,
                    &mut context.random,
                    (COMET_IMPACT_AGE, recipient),
                    Vec3::ZERO,
                    10,
                    0xe00,
                );
                last = last.max(end);
            }
            context.branch(None, 0).start(darkening(4, last))?;
        }
        if age == COMET_METEOR_AGE {
            for recipient in 0..context.recipients {
                let target = context
                    .recipient_points
                    .get(recipient)
                    .cloned()
                    .flatten()
                    .context("comet requires each recipient's attachment")?;
                let impact = target.position * Vec3::new(1.0, 0.0, 1.0);
                let (operations, poses) = meteor(context, &COMET_FLIGHT, impact, impact)?;
                let mut branch = context.branch(Some(recipient), 0);
                branch.start_all(operations)?;
                for (frame, (translation, rotation)) in poses.into_iter().enumerate() {
                    self.pending.at(
                        age + frame as u32,
                        Some(recipient),
                        meteor_points(&mut context.random, translation, rotation),
                    );
                }
            }
            for sound in [0x4c, 0x4d] {
                context.branch(None, 0).start(EffectOperation::Sound {
                    voice: SoundVoice::Group,
                    recipe: SoundRecipe::center(sound),
                })?;
            }
        }
        if age == COMET_IMPACT_AGE {
            for recipient in 0..context.recipients {
                let mut branch = context.branch(Some(recipient), 0);
                branch.start_all(impact(Vec3::ZERO, 25, 0xa00, 0x1600, 25))?;
                branch.start(EffectOperation::RevealRecipient)?;
            }
            context
                .branch(None, 0)
                .start(EffectOperation::ScreenOverlay(OverlayRamp::Rise {
                    updates: NonZeroU8::MIN,
                }))?;
        }
        self.pending.start_due(context, age)?;
        if age == COMET_IMPACT_AGE + 1 {
            context
                .branch(None, 0)
                .start(EffectOperation::ScreenOverlay(OverlayRamp::Reverse {
                    updates: NonZeroU8::new(8).context("overlay duration is zero")?,
                }))?;
        }
        if (COMET_IMPACT_AGE..COMET_RETURN_AGE).contains(&age) {
            for recipient in 0..context.recipients {
                context
                    .branch(Some(recipient), 0)
                    .start(bomb(Vec3::ZERO, 1000.0, 0x2800))?;
            }
        }
        Ok(Flow::until(
            age >= COMET_RETURN_AGE && self.pending.is_empty(),
        ))
    }
}

/// Lists the Comet2 ages that start a meteor.
const COMET2_METEOR_AGES: [u32; 6] = [8, 18, 28, 38, 48, 58];

/// Defines the meteor age that starts the impact.
const COMET2_IMPACT_DELAY: u32 = 9;

/// Defines the Comet2 age that reveals the first result.
const COMET2_REVEAL_AGE: u32 = 28;

/// Defines the Comet2 age that reveals the last results.
const COMET2_LAST_REVEAL_AGE: u32 = 68;

impl EffectBehavior for Comet2 {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            let points = context
                .recipient_points
                .iter()
                .map(|point| {
                    point
                        .as_ref()
                        .map(|point| point.position * Vec3::new(1.0, 0.0, 1.0))
                        .context("comet2 requires each recipient's attachment")
                })
                .collect::<Result<Vec<_>>>()?;
            self.reference = points
                .first()
                .cloned()
                .context("comet2 requires a recipient")?;
            let center = points.iter().sum::<Vec3>() / points.len() as f32;
            // Explosions born on the last meteor's age 24 draw through its age 31.
            let mut last = COMET2_METEOR_AGES[5] + 32;
            for meteor_age in COMET2_METEOR_AGES {
                // Native X/Z offsets [-3000, 2999] around the recipients' center.
                let point = center
                    + world_vec(Vec3::new(
                        context.random.random_range(-3000..3000) as f32,
                        0.0,
                        context.random.random_range(-3000..3000) as f32,
                    ));
                self.impacts.push(point);
                let offset = point - self.reference;
                let impact_age = meteor_age + COMET2_IMPACT_DELAY;
                for operation in impact(offset, 20, 0x800, 0x1200, 10) {
                    self.pending.at(impact_age, Some(0), operation);
                }
                let end = queue_stones(
                    &mut self.pending,
                    &mut context.random,
                    (impact_age, 0),
                    offset,
                    5,
                    0x1000,
                );
                last = last.max(end);
                // Native X/Z [-1280, 1279] and height 0..=1279 around the impact.
                for bomb_age in impact_age + 1..impact_age + 16 {
                    self.pending
                        .at(bomb_age, Some(0), bomb(offset, 1280.0, 0x2500));
                }
            }
            let mut effect = context.branch(None, 0);
            effect.start(darkening(8, last))?;
            for sound in [0x94, 0x19c] {
                effect.start(EffectOperation::Sound {
                    voice: SoundVoice::Group,
                    recipe: SoundRecipe {
                        sound,
                        placement: SoundPlacement::Recipients,
                    },
                })?;
            }
        }
        if let Some(index) = COMET2_METEOR_AGES.iter().position(|meteor| *meteor == age) {
            let point = self
                .impacts
                .get(index)
                .cloned()
                .context("comet2 meteor impact is absent")?;
            let (operations, poses) = meteor(context, &COMET2_FLIGHT, self.reference, point)?;
            let mut branch = context.branch(Some(0), 0);
            branch.start_all(operations)?;
            for (frame, (translation, rotation)) in poses.into_iter().enumerate() {
                self.pending.at(
                    age + frame as u32,
                    Some(0),
                    meteor_points(&mut context.random, translation, rotation),
                );
            }
        }
        self.pending.start_due(context, age)?;
        if age >= COMET2_REVEAL_AGE
            && (age - COMET2_REVEAL_AGE).is_multiple_of(8)
            && self.revealed < context.recipients
        {
            context
                .branch(Some(self.revealed), 0)
                .start(EffectOperation::RevealRecipient)?;
            self.revealed += 1;
        }
        if age == COMET2_LAST_REVEAL_AGE {
            while self.revealed < context.recipients {
                context
                    .branch(Some(self.revealed), 0)
                    .start(EffectOperation::RevealRecipient)?;
                self.revealed += 1;
            }
        }
        Ok(Flow::until(
            age >= COMET2_LAST_REVEAL_AGE && self.pending.is_empty(),
        ))
    }
}
