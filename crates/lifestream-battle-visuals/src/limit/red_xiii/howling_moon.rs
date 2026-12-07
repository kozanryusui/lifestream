//! Defines Howling Moon's moon surface, smoke and red arena tint.
//!
//! [`HowlingMoon`] runs an invocation-wide timeline at the acting actor. The
//! actor stream owns the howl motion.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Plays sounds `0x128` and `0x1aa` and modulates the arena by raw RGB `(64, 0, 0)`. |
//! | 2 | Shows the `MOON` surface behind the acting actor for 66 frames. |
//! | 58..=60 | Births sixteen `SMOKE_1` particles around the acting actor on each frame. |
//! | 65 | Reveals every result. |
//! | 76 | Ends the effect after the last smoke. |
//!
//! # Moon surface
//!
//! The surface is a camera-facing band of 255 horizontal strips at Q12 scale
//! `0xc80`, `2400` native units above the acting actor's root. Each strip is
//! `2048` native units wide and `8` high, so the band spans native Y
//! `-1024..1016` and texture rows `0..255`. It sits `extent + 384` native units
//! behind the root along the camera ray, at most `1900`. It draws without
//! blending on surface ages 13..=48 and additively otherwise. Its raw brightness
//! rises by `12` per frame to `96`, holds from age 8 and falls by `12` per frame
//! from age 57 to zero at age 65.
//!
//! Row boundary `r` (0 at the top) shifts along X by `a * sin(age * 0x80 + r * 0x20) >> 12`
//! native units, with Q12 angles. The amplitude is `a = cos(age * 0x55) * 0x800 >> 12`
//! on ages 0..=12, zero on ages 13..=48 and `a = sin((age - 49) * 0x40) * 0x800 >> 12`
//! from age 49.
//!
//! # Smoke
//!
//! Smoke starts on the ground `200..=279` native units from the acting actor at
//! a random angle and moves outward at `80..=129` native units per frame,
//! losing `1/8` of its speed each frame. It shows the sixteen `SMOKE_1` groups
//! at Q12 scale `0xc80 * (0xa00..=0xfff) >> 12`. Its raw gray holds `96` through
//! age 8 and falls by `16` per frame.
//!
//! # Arena tint
//!
//! The stage fade rises by `0x100` per frame to `0x800`, holds from age 8 and
//! falls by `0x100` per frame from age 62 until age 70 clears it. The arena
//! multiplies by white mixed toward the stage color by `(fade >> 4) / 0xff`.
//!
//! Native `(x, y, z)` converts to Bevy `(x, -y, -z) * 0.01`; native units per
//! battle frame convert to particle velocity by `0.01 * 30`. Raw packet gray
//! doubles below `128`, so raw `96` displays as `192 / 255`.
//!

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::recipe::StageRamp;
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::{
    asset::{
        EffectAsset, QuadSource, QuadWave, SpriteFrames, SpriteSource, SpriteTextures,
        TextureSource,
    },
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        ArenaFadeRecipe, ArenaTarget, EffectAnchor, EffectOperation, MeshAnimation, MeshAssetId,
        MeshMotion, MeshRecipe, MeshSample, MeshTexture, ParticleDistribution, ParticleIntegrator,
        ParticleRecipe, PointSelection, RadialBurst, SoundRecipe, SoundVoice, SpriteAssetId,
        SpriteChoice, SpriteColor, SpriteRecipe, SpriteScale, TextureAssetId,
    },
    schema::{EffectScript, EffectScriptEntry},
    wave::StripWave,
    BATTLE_SCALE,
};
use lifestream_battle::authoring::{color, BATTLE_RATE};
use lifestream_render::model::ModelDepth;

use anyhow::Result;
use bevy::prelude::*;
use lifestream_types::SoundChannel;
use std::borrow::Cow;

const START_SOUND: u16 = 0x128;
const START_SECOND_SOUND: u16 = 0x1aa;

/// Declares the moon surface, its texture, the smoke bank and the dispatch entry.
pub(crate) static HOWLING_MOON: EffectScript = EffectScript {
    name: "howling-moon",
    assets: &[
        moon(0, EffectBlend::Additive),
        moon(1, EffectBlend::Opaque),
        EffectAsset::Texture(TextureSource {
            asset: TextureAssetId(0),
            texture: "ff7/data/battle/moon.tex",
            palette: 0,
        }),
        EffectAsset::Sprite(SpriteSource::new(
            0,
            "ff7/data/battle/limit3/h_moon/smoke_1.s",
            SpriteTextures::Single("ff7/data/battle/limit3/h_moon/smoke_1.tex"),
            SpriteFrames::Range { start: 0, end: 16 },
            EffectBlend::Additive,
        )),
    ],
    entries: &EffectScriptEntry::start(&HOWLING_MOON_START),
};

/// Declares the moon band as mesh `asset` with the material blend `blend`.
const fn moon(asset: usize, blend: EffectBlend) -> EffectAsset {
    // The band is 2048 by 2040 native units in mesh-local Bevy units at the
    // battle scale; the sample scale 0xc80 / 0x1000 applies the Q12 scale.
    EffectAsset::Quad(QuadSource {
        asset: MeshAssetId(asset),
        size: Vec2::new(2048.0 * BATTLE_SCALE, 2040.0 * BATTLE_SCALE),
        // Texel columns 0..255 and rows 0..255 of the 256 by 256 page.
        uv: Rect {
            min: Vec2::ZERO,
            max: Vec2::splat(255.0 / 256.0),
        },
        cells: UVec2::new(1, 255),
        // A shape weight of one native unit shifts a boundary by 0.01 Bevy units;
        // the phase rises by 0x20 Q12 turns per boundary.
        wave: Some(QuadWave::Strip(StripWave {
            amplitude: BATTLE_SCALE,
            step: 0x20 as f32 * Angle::RADIANS_PER_UNIT,
            quantum: 0.0,
            bias: 0.0,
        })),
        blend,
        depth: ModelDepth::Automatic,
    })
}

/// Defines the first surface age that draws without blending.
const OPAQUE_START: u32 = 13;

/// Defines the first surface age after the unblended ages, which draws additively again.
const OPAQUE_END: u32 = 49;

/// Shows the moon behind the acting actor, then the smoke, and reveals the results.
#[derive(Clone, Copy)]
struct HowlingMoon {
    /// Behavior-owned moon distance behind the acting actor's root in Bevy world units, set at age 2.
    depth: f32,
}

/// Supplies the state cloned at each Howling Moon invocation.
static HOWLING_MOON_START: HowlingMoon = HowlingMoon { depth: 0.0 };

/// Defines the age that shows the moon surface.
const MOON_AGE: u32 = 2;

/// Defines the moon surface lifetime in battle frames.
const MOON_TICKS: u32 = 66;

/// Defines the age of the first smoke births.
const SMOKE_AGE: u32 = 58;

/// Defines the number of smoke birth frames.
const SMOKE_TICKS: u32 = 3;

/// Defines the smoke births on each birth frame.
const SMOKE_COUNT: u16 = 16;

/// Defines the age that reveals every result.
const REVEAL_AGE: u32 = 65;

/// Defines the age that clears the arena tint.
const CLEAR_AGE: u32 = 70;

/// Defines the age that ends the effect: the last smoke draws through age 75.
const RETURN_AGE: u32 = 76;

/// Defines the stage color: raw RGB `(64, 0, 0)`.
const TINT: Vec3 = color::flat_rgb(IVec3::new(64, 0, 0));

/// Defines the moon height: native Y `-2400` converts to Bevy Y `24`.
///
/// The band center lies 4 native units above the root's local origin, at
/// native Y `(-1024 + 1016) / 2`, scaled by Q12 `0xc80`.
const MOON_HEIGHT: f32 = (2400.0 + 4.0 * Q12(0xc80).to_f32()) * BATTLE_SCALE;

/// Defines the moon's Q12 scale `0xc80`.
const MOON_SCALE: f32 = Q12(0xc80).to_f32();

/// Returns the native strip-wave amplitude at a surface age.
///
/// The Q12 sine and cosine scale by `0x800 >> 12`, so the amplitude is `0x800` times the unit value.
fn amplitude(age: u32) -> f32 {
    match age {
        0..13 => (age as f32 * 0x55 as f32 * Angle::RADIANS_PER_UNIT).cos() * 2048.0,
        13..49 => 0.0,
        _ => ((age - 49) as f32 * 0x40 as f32 * Angle::RADIANS_PER_UNIT).sin() * 2048.0,
    }
}

/// Lists the smoke colors for each age: raw gray `96` through age 8, then `96 - (age - 9) * 16`.
static SMOKE_COLORS: [Vec4; 16] = {
    let mut colors = [Vec4::ONE; 16];
    let mut age = 0;
    while age < 16 {
        let raw = if age <= 8 {
            96
        } else {
            96 - (age as i32 - 9) * 16
        };
        let value = color::modulation(raw);
        colors[age] = Vec4::new(value, value, value, 1.0);
        age += 1;
    }
    colors
};

/// Raises the tint to Q12 `0x800` in eight frames, holds and lowers it from age 62 by `0x100` per frame.
const TINT_RAMP: StageRamp = StageRamp {
    delay: 0,
    rise_step: 0x100 << 16,
    rise_frames: 8,
    hold: 0x800,
    fall_age: 62,
    fall_from: 0x800 << 16,
    fall_step: 0x100 << 16,
};

/// Returns the moon surface sample at surface age `age`, `depth` world units behind the root.
fn surface(age: u32, depth: f32) -> MeshSample {
    let raw = match age {
        0..8 => age * 12,
        8..57 => 96,
        _ => 96 - (age - 57) * 12,
    };
    MeshSample {
        // Camera axes: the moon sits above the root and behind it on the camera ray.
        transform: Transform {
            translation: Vec3::new(0.0, MOON_HEIGHT, 0.0),
            scale: Vec3::splat(MOON_SCALE),
            ..Transform::IDENTITY
        },
        display_mix: color::keep(color::modulation(raw as i32)),
        radial: depth,
        shape: amplitude(age),
        // The phase rises by `age << 7` Q12 turns.
        phase: (age << 7) as f32 * Angle::RADIANS_PER_UNIT,
        ..MeshSample::IDENTITY
    }
}

/// Builds a camera-facing moon clip of band mesh `mesh` at the acting actor's ground root.
fn moon_clip(mesh: usize, samples: Vec<MeshSample>) -> MeshRecipe {
    MeshRecipe {
        mesh: MeshAssetId(mesh),
        texture: MeshTexture::Image(TextureAssetId(0)),
        anchor: EffectAnchor::source(PointSelection::Index(0)).ground(),
        motion: Some(MeshMotion::Camera),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

impl EffectBehavior for HowlingMoon {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            let mut effect = context.branch(None, 0);
            effect.start(EffectOperation::sound(SoundRecipe::center(START_SOUND)))?;
            effect.start(EffectOperation::Sound {
                voice: SoundVoice::Channel(SoundChannel::Channel2),
                recipe: SoundRecipe::center(START_SECOND_SOUND),
            })?;
            effect.start(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned((0..=CLEAR_AGE).map(|age| TINT_RAMP.weight(age)).collect()),
                    color: TINT,
                },
                target: ArenaTarget::Modulate,
            })?;
        }
        if age == MOON_AGE {
            // Native size is the world extent times 100; the band sits extent + 384
            // native units behind the root, at most 1900.
            let extent = context
                .source
                .as_ref()
                .map_or(0.0, |source| source.extent / BATTLE_SCALE);
            self.depth = ((extent.round() + 384.0).min(1900.0)) * BATTLE_SCALE;
        }
        let mut effect = context.branch(None, 0);
        if age == MOON_AGE {
            let samples: Vec<_> = (0..MOON_TICKS)
                .map(|age| MeshSample {
                    // The unblended ages draw through the opaque clip.
                    display_mix: if (OPAQUE_START..OPAQUE_END).contains(&age) {
                        Vec4::new(0.0, 0.0, 0.0, 1.0)
                    } else {
                        surface(age, self.depth).display_mix
                    },
                    ..surface(age, self.depth)
                })
                .collect();
            effect.start(EffectOperation::Mesh(moon_clip(0, samples)))?;
        }
        if age == MOON_AGE + OPAQUE_START {
            let samples = (OPAQUE_START..OPAQUE_END)
                .map(|age| surface(age, self.depth))
                .collect();
            effect.start(EffectOperation::Mesh(moon_clip(1, samples)))?;
        }
        if (SMOKE_AGE..SMOKE_AGE + SMOKE_TICKS).contains(&age) {
            effect.start(EffectOperation::ParticleBurst(ParticleRecipe {
                sprite: SpriteRecipe {
                    assets: SpriteChoice::Fixed(SpriteAssetId(0)),
                    color: SpriteColor::Steps(&SMOKE_COLORS),
                    anchor: EffectAnchor::source(PointSelection::Index(0)).ground(),
                    // 0xc80 * 0xa00 >> 12 = 0x7d0 and 0xc80 * 0xfff >> 12 = 0xc7f.
                    scale: SpriteScale::UniformRange {
                        min: Q12(0x7d0).to_f32(),
                        max: Q12(0xc7f).to_f32(),
                    },
                    ..SpriteRecipe::DEFAULT
                },
                count: SMOKE_COUNT,
                distribution: ParticleDistribution::Radial(RadialBurst {
                    radius: Vec2::new(200.0, 279.0) * BATTLE_SCALE,
                    height: Vec2::ZERO,
                    extent: 0.0,
                    speed: Vec2::new(80.0, 129.0) * BATTLE_SCALE * BATTLE_RATE,
                    vertical: Vec2::ZERO,
                }),
                // Each frame removes v >> 3 after the move.
                velocity_scale: Vec3::splat(7.0 / 8.0),
                integrator: ParticleIntegrator::PositionFirst,
                ..ParticleRecipe::DEFAULT
            }))?;
        }
        if age == REVEAL_AGE {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age >= RETURN_AGE))
    }
}
