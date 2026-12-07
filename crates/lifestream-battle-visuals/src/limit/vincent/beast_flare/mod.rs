//! Defines Beast Flare's four delayed bursts of Galian Beast (Limit `0x3f`).
//!
//! [`BeastFlare`] darkens the arena, captures the acting actor's attachment 10
//! at age 25 and sends four bursts from there to random points around the
//! target-mask center. Each burst draws the compiled sphere of [`data::BEAST`]
//! twice with `EXP_1` and additive blending. The actor stream owns the motions.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0..=73 | Multiplies the arena by black at stage fade `0` (ages 0..=7), `(age - 8) * 0x180` (8..=15), `0xc00` (16..=65) and `0xc00 - (age - 66) * 0x180` (66..=73). |
//! | 25 | Captures attachment 10, plays sound `0x14d` there and starts the four bursts. |
//! | 25 + delay | Burst `i` starts its 43 draws; the delay is `random % 7 + i`. |
//! | 45 + first delay | Plays sound `0x175` at the target-mask center when the first burst reaches age 20. |
//! | 62 | Reveals every result. |
//! | max(74, 68 + last delay) | Ends the effect after the last burst's final draw. |
//!
//! # Bursts
//!
//! Burst `i` turns a running yaw by `0x200 + random % 0x200` from a random start
//! and aims at the destination `center + r * (-sin, -cos)` in native X/Z, the
//! native direction `(0, 0, -0x1000)` turned by the yaw, with radius
//! `r = 1792 + random % 896`, and native Y `-896 + random % 448 - 224`. Native
//! velocities are `(trunc(dx / 6) * 2, trunc(dy / 6), trunc(dz / 6) * 2)`
//! from the captured point.
//!
//! | Burst age | Motion after the draw |
//! | --- | --- |
//! | 0..=5 | Adds the velocity; X and Z velocity lose `v >> 2`. |
//! | 6..=19 | Adds `sin(phase) * 80 >> 12` to native Y; the phase advances `150 + random % 44`. |
//! | 20..=42 | Spin speed loses `v >> 3`; the Q12 scale adds its step, which loses `trunc(step / 5)` and stays at zero or above. |
//!
//! The spin angle adds the speed `256 + random % 320` after every draw. The
//! start scale is `trunc(((0x1a00 * (0xd00 + random % 0x500)) >> 12) / 20)`
//! and the first scale step is six times that. Each burst keeps a random native
//! X and Z tilt.
//!
//! The first copy turns by the spin angle about native Y at the Q12 scale.
//! The second turns by `-0x400 - (angle >> 1)` at `trunc(scale / 3) * 2`.
//! Both then turn by the tilt (`Rx * Rz`).
//!
//! | Burst age | First copy raw RGB | Second copy raw RGB |
//! | --- | --- | --- |
//! | 0..=19 | `128` | `128` |
//! | 20..=42 | `128` toward `(192, 64, 64)` by `(age - 20) * 186` | `96` toward `(80, 40, 40)` by the same weight |
//!
//! From age 26 the mixed color goes toward black by `(age - 26) * 256`. The
//! packet doubles each raw lane, so raw 128 draws the texture unchanged.
//!
//! # Allowed differences
//!
//! - The packet's depth word does not order the faces; the bursts draw with
//!   the scene's depth test (allowed difference (b): the backend inherits the
//!   depth state of earlier draws, which the notes leave open).

use super::{mix_raw, tilted};
use crate::native::{native, world};
use crate::random::{centered, rand15, rand_mod};
use lifestream_battle::authoring::color;
use lifestream_battle::authoring::recipe::StageRamp;
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::{
    asset::{EffectAsset, LmdGeometry, LmdSource},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        ArenaFadeRecipe, ArenaTarget, EffectAnchor, EffectOperation, MeshAnimation, MeshAssetId,
        MeshRecipe, MeshSample, PointSelection, SoundRecipe,
    },
    schema::{EffectScript, EffectScriptEntry},
};
use lifestream_render::model::ModelDepth;

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::rngs::SmallRng;
use std::{borrow::Cow, sync::Arc};

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F64RoundMasked;

mod data;

/// Declares the burst mesh and the dispatch entry.
pub(crate) static BEAST_FLARE: EffectScript = EffectScript {
    name: "beast_flare",
    assets: &[EffectAsset::Lmd(LmdSource {
        asset: BURST,
        mesh: LmdGeometry::Table(&data::BEAST),
        uv_size: None,
        held_quads: 0,
        texture: Some("ff7/data/battle/limit2/beast/exp_1.tex"),
        shape: None,
        scale: 1.0,
        // Texture page 0x00ac selects additive blending.
        blend: EffectBlend::Additive,
        depth: ModelDepth::Automatic,
        palette: 0,
    })],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Identifies the burst mesh.
const BURST: MeshAssetId = MeshAssetId(0);

/// Defines the age that captures the acting point and starts the bursts.
const LAUNCH_AGE: u32 = 25;

/// Defines the age that reveals every result.
const RESULT_AGE: u32 = 62;

/// Defines the age of the owner's last update.
const OWNER_END: u32 = 74;

/// Defines the number of draws of each burst: ages 0..=42.
const BURST_DRAWS: usize = 43;

/// Defines the acting actor's attachment selector that the bursts start from.
const LAUNCH_POINT: usize = 10;

/// Defines the target-mask center's native height for the destinations.
const CENTER_Y: i32 = -896;

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: BeastFlare = BeastFlare { bursts: Vec::new() };

/// Darkens the arena, starts the bursts and reveals every result.
#[derive(Clone)]
struct BeastFlare {
    /// Bursts computed at the launch age, in birth order.
    bursts: Vec<Burst>,
}

/// Holds a burst's start age and both copies' draws.
#[derive(Clone)]
struct Burst {
    /// Effect age of the first draw.
    start: u32,
    /// First copy's samples, one per battle frame.
    first: Arc<[MeshSample]>,
    /// Second copy's samples, one per battle frame.
    second: Arc<[MeshSample]>,
}

/// Darkens the stage from age 8 to Q12 `0xc00` in eight frames, holds and lightens it from age 66 by `0x180` per frame.
const DARKNESS: StageRamp = StageRamp {
    delay: 8,
    rise_step: 0x180 << 16,
    rise_frames: 8,
    hold: 0xc00,
    fall_age: 66,
    fall_from: 0xc00 << 16,
    fall_step: 0x180 << 16,
};

/// Returns a copy's sample at a native position relative to the center.
///
/// `scale` is Q12 and `color` holds raw packet bytes.
fn sample(offset: IVec3, rotation: Quat, scale: i32, color: IVec3) -> MeshSample {
    MeshSample {
        transform: Transform {
            translation: world(offset),
            rotation,
            scale: Vec3::splat(Q12(scale).to_f32()),
        },
        display_mix: color::modulation_rgb(color).extend(1.0),
        ..MeshSample::IDENTITY
    }
}

/// Returns a copy's raw packet RGB on burst age `age`.
fn color(age: i32, base: i32, tint: IVec3) -> IVec3 {
    let base = IVec3::splat(base);
    if age < 20 {
        return base;
    }
    let mixed = mix_raw(base, tint, (age - 20) * 186);
    if age < 26 {
        mixed
    } else {
        mix_raw(mixed, IVec3::ZERO, (age - 26) * 256)
    }
}

/// Simulates burst `index` from the native launch point to its destination.
///
/// `origin` is the native target-mask center at native Y 0; the samples place
/// the burst relative to it.
fn burst(random: &mut SmallRng, index: i32, yaw: i32, launch: IVec3, origin: IVec3) -> Burst {
    let center = IVec3::new(origin.x, CENTER_Y, origin.z);
    // The compiled direction (0, 0, -0x1000) turned by the yaw: X = -sin, Z = -cos in Q12 axes.
    let direction = IVec2::new(-TRIG.sin(Angle(yaw)).0, -TRIG.sin(Angle(yaw + 0x400)).0);
    let radius = 1792 + rand_mod(random, 896);
    let destination = IVec3::new(
        center.x + Q12(direction.x).mul(radius),
        center.y + centered(random, 448),
        center.z + Q12(direction.y).mul(radius),
    );
    let mut phase = (rand15(random) & 1) * 0x800;
    // Integer division truncates toward zero before the doubling.
    let mut velocity = IVec3::new(
        (destination.x - launch.x) / 6 * 2,
        (destination.y - launch.y) / 6,
        (destination.z - launch.z) / 6 * 2,
    );
    let delay = rand_mod(random, 7) + index;
    let mut angle = (rand15(random) & 0xfff) as i16;
    let mut speed = (rand_mod(random, 0x140) + 0x100) as i16;
    let mut scale = Q12(0x1a00).mul(rand_mod(random, 0x500) + 0xd00) / 20;
    let mut step = scale * 6;
    let tilt = IVec2::new(rand15(random) & 0xfff, rand15(random) & 0xfff);
    let mut position = launch;
    let mut first = Vec::with_capacity(BURST_DRAWS);
    let mut second = Vec::with_capacity(BURST_DRAWS);
    for age in 0..BURST_DRAWS as i32 {
        let offset = position - origin;
        first.push(sample(
            offset,
            tilted(tilt, i32::from(angle)),
            scale,
            color(age, 128, IVec3::new(192, 64, 64)),
        ));
        second.push(sample(
            offset,
            tilted(tilt, -0x400 - i32::from(angle >> 1)),
            scale / 3 * 2,
            color(age, 96, IVec3::new(80, 40, 40)),
        ));
        angle = angle.wrapping_add(speed);
        if age < 6 {
            position += velocity;
            velocity.x -= velocity.x >> 2;
            velocity.z -= velocity.z >> 2;
        } else if age < 20 {
            position.y += TRIG.sin(Angle(phase)).mul(80);
            phase += rand_mod(random, 44) + 150;
        } else {
            speed -= speed >> 3;
            scale += step;
            step = (step - step / 5).max(0);
        }
    }
    Burst {
        start: LAUNCH_AGE + delay as u32,
        first: first.into(),
        second: second.into(),
    }
}

impl BeastFlare {
    /// Returns the age after the last burst's final draw, or the owner's end.
    fn end(&self) -> u32 {
        self.bursts
            .iter()
            .map(|burst| burst.start + BURST_DRAWS as u32)
            .fold(OWNER_END, u32::max)
    }
}

impl EffectBehavior for BeastFlare {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            context.branch(None, 0).start(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(DARKNESS.weights(OWNER_END)),
                    color: Vec3::ZERO,
                },
                target: ArenaTarget::Modulate,
            })?;
        }
        if age == LAUNCH_AGE {
            let launch = context
                .source
                .as_ref()
                .and_then(|source| source.attachments[LAUNCH_POINT])
                .context("beast flare requires the acting actor's attachment 10")?;
            let launch = native(launch);
            let origin = native(context.origin);
            let mut yaw = rand15(&mut context.random) & 0xfff;
            self.bursts = (0..4)
                .map(|index| {
                    yaw += 0x200 + (rand15(&mut context.random) & 0x1ff);
                    burst(&mut context.random, index, yaw, launch, origin)
                })
                .collect();
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe::at(
                    0x14d,
                    EffectAnchor::source(PointSelection::Attachment(LAUNCH_POINT)),
                )))?;
        }
        // The first burst that reaches age 20 plays the sound.
        let first_start = self.bursts.iter().map(|burst| burst.start).min();
        if first_start.map(|start| start + 20) == Some(age) {
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe::at(
                    0x175,
                    EffectAnchor::INVOCATION,
                )))?;
        }
        let births: Vec<_> = self
            .bursts
            .iter()
            .filter(|burst| burst.start == age)
            .flat_map(|burst| [burst.first.clone(), burst.second.clone()])
            .collect();
        for samples in births {
            // The samples hold positions relative to the target-mask center at native Y 0.
            context
                .branch(None, 0)
                .start(EffectOperation::Mesh(MeshRecipe {
                    mesh: BURST,
                    anchor: EffectAnchor::INVOCATION,
                    animation: MeshAnimation::Samples(samples),
                    ..MeshRecipe::DEFAULT
                }))?;
        }
        if age == RESULT_AGE {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age >= OWNER_END && age >= self.end()))
    }
}
