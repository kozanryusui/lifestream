//! Defines Chocobuckle (`CONFDAT` projectile), a chocobo that hops from the acting actor onto the recipient.
//!
//! [`Chocobuckle`] simulates the original's integer projectile on age 0 and
//! plays the `CONFDAT` model along it. The projectile drives the model
//! position, sounds, ground dust and the landing sparkles. The original
//! targets the lowest selected actor; the definition targets the first
//! recipient.
//!
//! # Projectile states
//!
//! Positions are native units; the start point takes X/Z from the acting
//! actor's first attachment and Y from its attachment selector 10 minus 1120.
//! The target point is the recipient's attachment selector 10, with a
//! nonnegative Y replaced by -100. The flight direction is the normalized
//! horizontal vector toward it, or the acting actor's facing for a self-target.
//! The horizontal speed starts at 90.
//!
//! | State | Work per frame |
//! | --- | --- |
//! | 0 | Shows the model on the next frame; plays sound `0x1a1`. |
//! | 1 | Descends 42 per frame. After age 16 it jumps: velocity Y -300, acceleration 68; speed + 20; sound `0x19f`. |
//! | 2 | Integrates while above the ground and clamps to the ground. On the ground it hops again (velocity Y -380, acceleration 96, speed + 20, sound `0x99`) while the target is farther than `(n * speed * 2)`, with `n` the simulated hop frames; otherwise it leaps to the target with velocity Y -1800, acceleration 220 and sound `0x1a9`. |
//! | 3 | Falls until it reaches the target height, then bounces with a spin. |
//! | 4 | Integrates for 20 frames above native Y -160 and bounces again when it reaches it. On its fifth frame the model starts to hide and the result reveals. |
//! | 5 | Retires. |
//!
//! Integration adds the velocity to the position and the acceleration to the
//! Y velocity, then removes `acceleration >> 4` from the acceleration.
//!
//! # Particles
//!
//! - Ground dust: on each frame that ends on or below the ground, an emitter
//!   starts 22 `SMOKE_1` sprites on the next frame, native 60 above the
//!   projectile. They spread horizontally and draw groups 0..=11 at raw RGB 64.
//! - Sparkles: on the frame that starts the bounces, an emitter starts 24
//!   `CONFU_1` sprites on the next frame. They spread, rise and fall back with
//!   their own bounces and draw 21 frames with flickering raw RGB.
//! - Both emitters stop when the effect holds 96 tasks: the projectile, the
//!   completion guard, the emitters and the live sprites.
//! - Sprites face the camera and move native `scale >> 3` units toward it.
//!
//! # Differences
//!
//! - The original rotates a stored reference direction in place by the acting
//!   actor's facing on every cast, and the bounce spin sign compares the flight
//!   direction with it. Lifestream rotates the unchanged reference once per
//!   cast, which is the first cast's behavior (shared state between casts).
//! - The task limit counts the tasks of this effect. Tasks of other effects
//!   that run at the same time also count in the original (shared state).

use crate::native::{native, word, world_float, wrap};
use crate::random::rand15;
use lifestream_battle::authoring::color;
use lifestream_fixed::vector::normalize_exact;
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, ModelSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorRadial, EffectAnchor, EffectOperation, FrameHeading, FrameRecipe, FrameSlot,
        ModelAssetId, ModelRecipe, ModelSlot, ParticleDistribution, ParticleIntegrator,
        ParticleRecipe, SoundRecipe, SpriteAssetId, SpriteChoice, SpriteColor, SpritePlayback,
        SpriteRecipe, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;
use std::{borrow::Cow, sync::Arc};

/// Declares the chocobo package, the sparkle and dust banks and the dispatch entry.
pub(crate) static CHOCOBUCKLE: EffectScript = EffectScript {
    name: "chocobuckle",
    assets: &[
        EffectAsset::Model(ModelSource {
            asset: ModelAssetId(0),
            prefix: "ff7/data/battle/confdat",
        }),
        EffectAsset::Sprite(SpriteSource::new(
            SPARKLE.0,
            "ff7/data/battle/confu_1.s",
            SpriteTextures::Single("ff7/data/battle/confu_1.tex"),
            SpriteFrames::Range { start: 0, end: 1 },
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            DUST.0,
            "ff7/data/battle/blue/chyobo/smoke_1.s",
            SpriteTextures::Single("ff7/data/battle/blue/chyobo/smoke.tex"),
            SpriteFrames::Range {
                start: 0,
                end: DUST_TICKS,
            },
            EffectBlend::Additive,
        )),
    ],
    entries: &EffectScriptEntry::start(&BEHAVIOR),
};

/// Holds the initial behavior state that each invocation clones.
static BEHAVIOR: Chocobuckle = Chocobuckle {
    steps: Vec::new(),
    tasks: Vec::new(),
    center: Vec3::ZERO,
};

/// Plays the simulated projectile, its model, sounds and particles.
///
/// Action bindings must supply the acting actor's first attachment and
/// attachment selector 10 and the first recipient's attachment selector 10.
#[derive(Clone)]
struct Chocobuckle {
    /// Projectile frames in worker age order, simulated on age 0.
    steps: Vec<Step>,
    /// Last age of each live task that counts toward the task limit.
    tasks: Vec<u32>,
    /// World origin of the placement frame: the invocation position on the ground.
    center: Vec3,
}

/// Records the projectile state after a worker frame.
#[derive(Clone)]
struct Step {
    /// Projectile position in native units.
    position: IVec3,
    /// Model X and Z angles in units of `0x1000` per turn.
    spin: IVec2,
    /// Sound that the frame plays at the projectile.
    sound: Option<u16>,
    /// Reports that the frame starts the ground dust emitter.
    dust: bool,
    /// Reports that the frame starts the sparkle emitter.
    sparkles: bool,
    /// Reports that the frame hides the model and reveals the result.
    hit: bool,
}

/// Identifies the sparkle bank (`CONFU_1`, descriptor 0).
const SPARKLE: SpriteAssetId = SpriteAssetId(0);

/// Identifies the dust bank (`SMOKE_1`, descriptor 1).
const DUST: SpriteAssetId = SpriteAssetId(1);

/// Identifies the placement frame: world axes at the invocation position on the ground.
const FRAME: usize = 0;

/// Defines the dust display duration in battle frames: groups 0..=11.
const DUST_TICKS: usize = 12;

/// Defines the sparkle display duration in battle frames: ages 0..=20.
const SPARKLE_TICKS: usize = 21;

/// Defines the hide fade of the model in battle frames.
const VANISH_TICKS: u8 = 14;

/// Defines the task limit of the burst emitters.
const TASK_LIMIT: usize = 96;

/// Defines the projectile and completion guard tasks that count while the projectile runs.
const FIXED_TASKS: usize = 2;

/// Counts the frames of a simulated hop until it lands at native height `floor`.
///
/// The simulation adds the velocity and acceleration once before the loop, then
/// integrates each iteration; it stops on a descent that reaches `floor` or
/// after 99 iterations.
fn hop_frames(velocity: i32, acceleration: i32, floor: i32) -> i32 {
    let mut position = velocity;
    let mut velocity = velocity + acceleration;
    let mut acceleration = acceleration;
    let mut frames = 0;
    loop {
        if frames > 0x62 {
            return frames;
        }
        position += velocity;
        velocity += acceleration;
        acceleration -= acceleration >> 4;
        if floor <= position && velocity > 0 {
            return frames;
        }
        frames += 1;
    }
}

/// Simulates the projectile states with the original's 16-bit integer motion.
///
/// `start` and `target` are native points, `direction` is the Q12 flight
/// direction and `reference` is the Q12 reference direction for the spin sign.
fn simulate(
    context: &mut EffectContext,
    start: IVec3,
    target: IVec3,
    direction: IVec3,
    reference: IVec3,
) -> Vec<Step> {
    let mut steps = Vec::new();
    let mut position = start;
    let mut velocity = IVec3::ZERO;
    let mut acceleration = 0;
    let mut speed = 90;
    let mut direction = direction;
    let mut state = 0;
    let mut terminal = 99;
    let mut spin = IVec2::ZERO;
    let mut step = IVec2::ZERO;
    // Integrates a frame with 16-bit position and velocity words.
    let integrate = |position: &mut IVec3, velocity: &mut IVec3, acceleration: &mut i32| {
        *position = wrap(*position + *velocity);
        velocity.y = word(velocity.y + *acceleration);
        *acceleration -= *acceleration >> 4;
    };
    for age in 0.. {
        let mut sound = None;
        let mut hit = false;
        match state {
            0 => {
                state = 1;
                sound = Some(0x1a1);
            }
            1 => {
                position.y += 42;
                if age > 16 {
                    velocity = IVec3::new(
                        Q12(direction.x).mul(speed),
                        -300,
                        Q12(direction.z).mul(speed),
                    );
                    acceleration = 68;
                    speed += 20;
                    state = 2;
                    sound = Some(0x19f);
                }
            }
            2 => {
                if position.y < 0 {
                    integrate(&mut position, &mut velocity, &mut acceleration);
                    position.y = position.y.min(0);
                } else {
                    let reach = hop_frames(-380, 0x60, 0) * speed * 2;
                    let (unit, squared) = normalize_exact(IVec3::new(
                        target.x - position.x,
                        0,
                        target.z - position.z,
                    ));
                    direction = unit;
                    if reach * reach < squared {
                        velocity = IVec3::new(Q12(unit.x).mul(speed), -380, Q12(unit.z).mul(speed));
                        acceleration = 0x60;
                        sound = Some(0x99);
                    } else {
                        let frames = hop_frames(-0x708, 0xdc, target.y).max(1);
                        let distance = (squared as f32).sqrt() as i32;
                        velocity = IVec3::new(
                            Q12(unit.x).mul(distance / frames),
                            -0x708,
                            Q12(unit.z).mul(distance / frames),
                        );
                        acceleration = 0xdc;
                        state = 3;
                        sound = Some(0x1a9);
                    }
                    position.y += velocity.y;
                    velocity.y += acceleration;
                    if state == 2 {
                        speed += 20;
                    }
                }
            }
            3 => {
                if position.y < target.y || velocity.y < 0 {
                    integrate(&mut position, &mut velocity, &mut acceleration);
                    position.y = position.y.min(target.y);
                } else {
                    let mut first = context.random.random_range(0..0x42) + 0x84;
                    // The sign test adds the middle components instead of multiplying
                    // them; both are zero for horizontal directions.
                    if direction.x * reference.x
                        + direction.y
                        + reference.y
                        + direction.z * reference.z
                        < 0
                    {
                        first = -first;
                    }
                    let second = (context.random.random_range(0..0x18) + 0x30)
                        * ((rand15(&mut context.random) & 1) - 1);
                    step = IVec2::new(first, second);
                    let horizontal = context.random.random_range(0..0x50) + 0xa0;
                    velocity = IVec3::new(
                        Q12(direction.x).mul(horizontal),
                        -(context.random.random_range(0..0x78) + 400),
                        Q12(direction.z).mul(horizontal),
                    );
                    acceleration = context.random.random_range(0..0x28) + 0x46;
                    position.y += velocity.y;
                    velocity.y += acceleration;
                    state = 4;
                    terminal = 0;
                }
            }
            4 => {
                if terminal < 20 {
                    integrate(&mut position, &mut velocity, &mut acceleration);
                    if position.y > -0xa0 {
                        position.y = -0xa0;
                    }
                } else {
                    state = 5;
                }
                hit = terminal == 4;
                if position.y >= -0xa0 {
                    velocity.y = -(context.random.random_range(0..0x32) + 0xfa);
                    acceleration = context.random.random_range(0..0x1e) + 0x32;
                    position.y += velocity.y;
                    velocity.y += acceleration;
                }
                terminal += 1;
            }
            _ => {
                steps.push(Step {
                    position,
                    spin,
                    sound: None,
                    dust: position.y >= 0,
                    sparkles: false,
                    hit: false,
                });
                return steps;
            }
        }
        if terminal < 20 {
            spin = (spin + step).map(word);
        }
        steps.push(Step {
            position,
            spin,
            sound,
            dust: position.y >= 0,
            sparkles: terminal == 0,
            hit,
        });
        // The original caps the hop simulation at 99 frames per hop; this bounds
        // a projectile that never reaches its target.
        if age > 4096 {
            return steps;
        }
    }
    steps
}

/// Returns the sparkle colors for flicker phase `phase`.
///
/// The raw byte is `age * 17` before age 6, 104 on ages 6..=11 and
/// `104 - (age - 12) * 13` afterward; it doubles on ages with `age & 3 == phase`.
/// Rendering doubles raw channels and saturates at 255.
fn sparkle_colors(phase: i32) -> Arc<[Vec4]> {
    (0..SPARKLE_TICKS as i32)
        .map(|age| {
            let mut raw = match age {
                0..6 => age * 17,
                6..12 => 104,
                _ => 104 - (age - 12) * 13,
            };
            if age & 3 == phase {
                raw = (raw << 1) & 0xff;
            }
            let display = color::modulation(raw);
            Vec4::new(display, display, display, 1.0)
        })
        .collect()
}

/// Returns a Q12 horizontal direction from two random components in `[-2048, 2047]`.
fn spread(context: &mut EffectContext) -> IVec3 {
    let x = context.random.random_range(0..0x1000) - 0x800;
    let z = context.random.random_range(0..0x1000) - 0x800;
    normalize_exact(IVec3::new(x, 0, z)).0
}

impl Chocobuckle {
    /// Reports whether an emitter may start another task on `age` while `emitters` emitters run.
    fn admits(&self, age: u32, emitters: usize) -> bool {
        let live = self.tasks.iter().filter(|last| **last >= age).count();
        let projectile = if (age as usize) < self.steps.len() {
            FIXED_TASKS
        } else {
            1
        };
        live + projectile + emitters < TASK_LIMIT
    }

    /// Builds a sprite that follows `path`, a list of native positions.
    fn sprite(
        &self,
        asset: SpriteAssetId,
        ticks: usize,
        scale: i32,
        color: SpriteColor,
        path: Vec<IVec3>,
    ) -> EffectOperation {
        let path: Vec<Vec3> = path
            .into_iter()
            .map(|position| world_float(position) - self.center)
            .collect();
        let origin = path.first().cloned().unwrap_or(Vec3::ZERO);
        EffectOperation::ParticleBurst(ParticleRecipe {
            sprite: SpriteRecipe {
                assets: SpriteChoice::Fixed(asset),
                playback: if asset == DUST {
                    SpritePlayback::Bank
                } else {
                    SpritePlayback::Hold {
                        frame: SpriteChoice::Fixed(0),
                        ticks: ticks as u16,
                    }
                },
                color,
                anchor: EffectAnchor {
                    // The sprite moves native `scale >> 3` units toward the camera along its view ray.
                    radial: AnchorRadial::Fixed {
                        distance: -((scale >> 3) as f32) * BATTLE_SCALE,
                    },
                    ..EffectAnchor::frame(FRAME, Vec3::ZERO)
                },
                scale: SpriteScale::uniform(Q12(scale).to_f32()),
                ..SpriteRecipe::DEFAULT
            },
            distribution: ParticleDistribution::Independent {
                position: VectorSpread::Fixed { value: origin },
                velocity: VectorSpread::Fixed { value: Vec3::ZERO },
            },
            integrator: ParticleIntegrator::Path(path.into()),
            ..ParticleRecipe::DEFAULT
        })
    }

    /// Builds a dust sprite at native `position` (the projectile point).
    ///
    /// The radius is `1120 + random % 448`; each frame moves the sprite by
    /// `trunc((direction * radius >> 12) / 12)` horizontally. The Q12 scale is
    /// `5461 * ((random & 0x7ff) + 0xa00) >> 12`.
    fn dust(&self, context: &mut EffectContext, position: IVec3) -> EffectOperation {
        let direction = spread(context);
        let radius = 1120 + context.random.random_range(0..0x1c0);
        let velocity = IVec3::new(
            Q12(direction.x).mul(radius) / 12,
            0,
            Q12(direction.z).mul(radius) / 12,
        );
        let scale = Q12(0x1555).mul(context.random.random_range(0..0x800) + 0xa00);
        let mut point = position - IVec3::new(0, 60, 0);
        let mut path = Vec::with_capacity(DUST_TICKS);
        for _ in 0..DUST_TICKS {
            path.push(point);
            point = wrap(point + velocity);
        }
        // Raw RGB 0x40.
        let gray = color::modulation(64);
        self.sprite(DUST, DUST_TICKS, scale, SpriteColor::gray(gray), path)
    }

    /// Builds a sparkle sprite at native `position` (the projectile point).
    ///
    /// The radius is `1120 + 224 + random % 672`; each frame moves the sprite by
    /// `trunc((direction * radius >> 12) / 10)` horizontally. The Y velocity
    /// starts at `-(60 + random % 380)` and gains an acceleration of
    /// `28 + random % 72`. A sprite on or below the ground takes a new Y
    /// velocity `-(40 + random % 300)` and adds `random % 50` to its acceleration.
    fn sparkle(&self, context: &mut EffectContext, position: IVec3) -> EffectOperation {
        let direction = spread(context);
        let radius = 1120 + 0xe0 + context.random.random_range(0..0x2a0);
        let mut velocity = IVec3::new(
            Q12(direction.x).mul(radius) / 10,
            -(context.random.random_range(0..0x17c) + 0x3c),
            Q12(direction.z).mul(radius) / 10,
        );
        let scale = Q12(0xaaa).mul(context.random.random_range(0..0xc00) + 0xa00);
        let phase = context.random.random_range(0..4);
        let mut acceleration = context.random.random_range(0..0x48) + 0x1c;
        let mut point = position;
        let mut path = Vec::with_capacity(SPARKLE_TICKS);
        for _ in 0..SPARKLE_TICKS {
            path.push(point);
            point = wrap(point + velocity);
            velocity.y = word(velocity.y + acceleration);
            acceleration -= acceleration >> 4;
            if point.y >= 0 {
                velocity.y = -(context.random.random_range(0..300) + 0x28);
                acceleration += context.random.random_range(0..0x32);
            }
        }
        self.sprite(
            SPARKLE,
            SPARKLE_TICKS,
            scale,
            SpriteColor::Track(sparkle_colors(phase)),
            path,
        )
    }

    /// Simulates the projectile and starts the placement frame and the model on age 0.
    fn start(&mut self, context: &mut EffectContext) -> Result<Vec<EffectOperation>> {
        let source = context
            .source
            .as_ref()
            .context("chocobuckle requires the acting actor")?;
        let base = source.position;
        let height = source
            .attachments
            .get(10)
            .cloned()
            .flatten()
            .context("chocobuckle requires the acting actor's attachment selector 10")?;
        let source_placement = source.placement;
        // Native yaw is the negated Bevy yaw in units of 0x1000 per turn.
        let (yaw, _, _) = source.rotation.to_euler(EulerRot::YXZ);
        let facing = Angle::units_from_radians(-yaw).round() as i32;
        let recipient = context
            .recipient_points
            .first()
            .cloned()
            .flatten()
            .context("chocobuckle requires the first recipient's attachments")?;
        let mut target = native(
            recipient
                .attachments
                .get(10)
                .cloned()
                .flatten()
                .context("chocobuckle requires the recipient's attachment selector 10")?,
        );
        if target.y >= 0 {
            target.y = -100;
        }
        let start = IVec3::new(native(base).x, native(height).y - 1120, native(base).z);
        // The reference direction (0, 0, -0x1000) turned by the native yaw:
        // x = -0x1000 * sin(yaw), z = -0x1000 * cos(yaw), truncated.
        let angle = Angle(facing).radians();
        let reference = IVec3::new(
            (-4096.0 * angle.sin()) as i32,
            0,
            (-4096.0 * angle.cos()) as i32,
        );
        let self_target = recipient.placement.distance(source_placement) < BATTLE_SCALE;
        let direction = if self_target {
            reference
        } else {
            normalize_exact(IVec3::new(target.x - start.x, 0, target.z - start.z)).0
        };
        self.steps = simulate(context, start, target, direction, reference);
        self.center = Vec3::new(context.origin.x, 0.0, context.origin.z);
        let hit = self
            .steps
            .iter()
            .position(|step| step.hit)
            .context("chocobuckle projectile never reaches its target")? as u16;
        // The show event applies on age 1; the hide event of age `hit` starts the
        // fade on age `hit + 2`, which ends after VANISH_TICKS frames.
        let ticks = hit + 2 + u16::from(VANISH_TICKS) - 1;
        let yaw = Quat::from_rotation_y(yaw);
        let poses: Vec<Transform> = (1..=usize::from(ticks))
            .map(|age| {
                let step = self.steps.get(age).or(self.steps.last());
                let (position, spin) = step
                    .map(|step| (step.position, step.spin))
                    .unwrap_or((start, IVec2::ZERO));
                Transform {
                    translation: world_float(position) - self.center,
                    rotation: yaw * euler_yxz(IVec3::new(spin.x, 0, spin.y)),
                    scale: Vec3::ONE,
                }
            })
            .collect();
        Ok(vec![
            EffectOperation::CaptureFrame(FrameRecipe {
                slot: FrameSlot(FRAME),
                origin: EffectAnchor::INVOCATION.ground(),
                axes: Vec3::ONE,
                // A frame that faces world +Z keeps world axes.
                heading: FrameHeading::Direction(Vec3::Z),
                offset: Vec3::ZERO,
                reach: None,
                floor: false,
            }),
            EffectOperation::Model(ModelRecipe {
                asset: ModelAssetId(0),
                slot: ModelSlot(0),
                ticks,
                anchor: EffectAnchor::frame(FRAME, Vec3::ZERO),
                poses: Cow::Owned(poses),
                vanish: VANISH_TICKS,
                ..ModelRecipe::DEFAULT
            }),
        ])
    }
}

impl EffectBehavior for Chocobuckle {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let mut operations = Vec::new();
        let mut delayed = Vec::new();
        if age == 0 {
            operations.extend(self.start(context)?);
        }
        let step = self.steps.get(age as usize).cloned();
        if let Some(step) = &step {
            if let Some(sound) = step.sound {
                operations.push(EffectOperation::sound(SoundRecipe::at(
                    sound,
                    EffectAnchor::frame(FRAME, world_float(step.position) - self.center),
                )));
            }
            if step.hit {
                context.reveal_recipients()?;
            }
        }
        // Emitters start on the frame after their birth frame.
        if let Some(previous) = age
            .checked_sub(1)
            .and_then(|age| self.steps.get(age as usize))
        {
            let previous = previous.clone();
            let emitters = usize::from(previous.dust) + usize::from(previous.sparkles);
            if previous.dust {
                for _ in 0..22 {
                    if !self.admits(age, emitters) {
                        break;
                    }
                    delayed.push(self.dust(context, previous.position));
                    self.tasks.push(age + DUST_TICKS as u32 - 1);
                }
            }
            if previous.sparkles {
                for _ in 0..24 {
                    if !self.admits(age, emitters) {
                        break;
                    }
                    delayed.push(self.sparkle(context, previous.position));
                    self.tasks.push(age + SPARKLE_TICKS as u32 - 1);
                }
            }
        }
        let mut branch = context.branch(None, 0);
        branch.start_all(operations.into_iter().chain(delayed))?;
        let model_end = self
            .steps
            .iter()
            .position(|step| step.hit)
            .map_or(0, |hit| hit as u32 + 2 + u32::from(VANISH_TICKS));
        let particles_end = self.tasks.iter().max().map_or(0, |last| last + 1);
        let done = age as usize >= self.steps.len() && age >= model_end && age >= particles_end;
        Ok(Flow::until(done))
    }
}
