//! Defines MAGMA2, a fountain of magma drops from the acting enemy under a red screen.
//!
//! Eruption and L3 Flare play [`MAGMA2`](crate::enemy::magma2::MAGMA2) (enemy effect `0x76`).
//! [`Magma2`] is a mask-wide owner: the drops rise from the acting enemy's attacker selector 8
//! point and no recipient point places them.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Saves the source point and plays sound `0x165` at it. |
//! | 0..=79 | Draws the red screen overlay `(I, 0, 0)`; `I` rises by 8 per tick on ages 0..=15 and falls by 8 on ages 65..=79 after the draw. |
//! | 0..=79 | Moves the camera focus by native Y `+0x40` on even ages and `-0x40` on odd ages; the change reaches the view on the next tick. |
//! | 0..=59 | Starts `floor((60 - e) / 5) + 1` drops at emitter age `e`, 402 attempts in total. |
//! | 60 | Reveals every result. |
//! | 80 | Returns; drops in flight finish their own lifetimes. |
//!
//! # Drops
//!
//! A drop born at emitter age `e` has native velocity
//! `(cos t * r >> 12, ((sin(e << 10) * 20) >> 12) - 350 + 2 * e,
//! sin t * r >> 12)` for a random angle `t` and `r` in `0..=199`, and Q12
//! scale `0x1800 - 30 * e + 0x200 * n` for `n` in `0..=3`. The drop starts at
//! the source point plus the X/Z offset `(cos t' * r' >> 12, sin t' * r' >> 12)`
//! of the previous drop of the same tick.
//!
//! Each tick a drop adds its velocity to its position and 20 to its Y
//! velocity, starting on its birth tick before its first draw. When the Y
//! velocity first turns from negative to nonnegative, the fade age starts at
//! 1; it advances by 1 per tick and frees the record at 16. The drop draws
//! the single `MAGMA` sprite group with gray `0x80 - 8 * p` of 128, white at
//! fade age `p = 0`.
//!
//! # Differences
//!
//! - The first drop of each tick reads its placement angle and radius from
//!   uninitialized values; it starts at the source point here.
//! - The original keeps the overlay intensity between casts, so a cast after
//!   another starts at 8; each cast starts at zero here.
//! - The original keeps the drops in a pool of 300 records and an attempt on
//!   a full pool starts nothing. Every attempt starts a drop here, as
//!   Lifestream has no such capacity limit.

use crate::native::world_float;
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::{
    asset::{EffectAsset, QuadSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorSlot, CameraRecipe, EffectAnchor, EffectOperation, MeshAnimation, MeshAssetId,
        MeshMotion, MeshRecipe, MeshSample, ParticleDistribution, ParticleIntegrator,
        ParticleRecipe, PointSelection, ScreenOrigin, SoundRecipe, SpriteAssetId, SpriteChoice,
        SpriteColor, SpritePlayback, SpriteRecipe, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::sync::Arc;

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F32Trunc;

/// Declares MAGMA2's drop bank, overlay quad and its dispatch entry.
pub(crate) static MAGMA2: EffectScript = EffectScript {
    name: "magma2",
    assets: &[
        // Packed palette rows 480 give row 0 of the single-palette `CHIKA00` image.
        EffectAsset::Sprite(SpriteSource::new(
            DROP.0,
            "ff7/data/battle/special/magma2/magma.s",
            SpriteTextures::Single("ff7/data/battle/special/magma2/chika00.tex"),
            SpriteFrames::Range { start: 0, end: 1 },
            EffectBlend::Additive,
        )),
        EffectAsset::Quad(QuadSource::viewport(OVERLAY, EffectBlend::Additive)),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Selects the `MAGMA` drop bank.
const DROP: SpriteAssetId = SpriteAssetId(0);
/// Selects the red overlay quad.
const OVERLAY: MeshAssetId = MeshAssetId(0);
/// Identifies the saved source point.
const ORIGIN: usize = 0;
/// Defines the owner age at which the root returns.
const OWNER_TICKS: u32 = 80;
/// Defines the emitter age at which births stop.
const EMITTER_TICKS: u32 = 60;
/// Defines the owner age that reveals every result.
const REVEAL_AGE: u32 = 60;

/// Plays the drop fountain, the red overlay, the focus shake and the result reveals.
#[derive(Clone)]
struct Magma2 {
    /// Drops born on the previous tick, which draw first on this tick.
    pending: Vec<EffectOperation>,
}

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: Magma2 = Magma2 {
    pending: Vec::new(),
};

/// Builds the red overlay: intensity `I` drawn as additive RGB `(I, 0, 0) / 255`.
fn overlay() -> MeshRecipe {
    let mut intensity = 0_i32;
    let samples: Vec<MeshSample> = (0..OWNER_TICKS)
        .map(|age| {
            let shown = intensity;
            if age < 16 {
                intensity += 8;
            }
            if age >= 65 {
                intensity -= 8;
            }
            MeshSample {
                display_mix: Vec4::new(color::flat(shown), 0.0, 0.0, 1.0),
                ..MeshSample::IDENTITY
            }
        })
        .collect();
    MeshRecipe {
        mesh: OVERLAY,
        motion: Some(MeshMotion::Screen(ScreenOrigin::CENTER)),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Builds a drop from its native start offset, velocity and Q12 scale.
fn drop(start: IVec3, velocity: IVec3, scale: i32) -> EffectOperation {
    let mut position = start;
    let mut velocity = velocity;
    let mut fade = 0;
    let mut path = Vec::new();
    let mut colors = Vec::new();
    loop {
        position += velocity;
        let old = velocity.y;
        velocity.y += 20;
        if fade == 0 {
            if old < 0 && velocity.y >= 0 {
                fade = 1;
            }
        } else {
            fade += 1;
            if fade == 16 {
                break;
            }
        }
        path.push(world_float(position));
        let gray = color::modulation(0x80 - 8 * fade);
        colors.push(Vec4::new(gray, gray, gray, 1.0));
    }
    let first = path.first().cloned().unwrap_or(Vec3::ZERO);
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::saved(ORIGIN).unshifted(),
            assets: SpriteChoice::Fixed(DROP),
            playback: SpritePlayback::Hold {
                frame: SpriteChoice::Fixed(0),
                ticks: path.len() as u16,
            },
            scale: SpriteScale::uniform(Q12(scale).to_f32()),
            color: SpriteColor::Track(Arc::from(colors)),
            ..SpriteRecipe::DEFAULT
        },
        count: 1,
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: first },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        integrator: ParticleIntegrator::Path(Arc::from(path)),
        ..ParticleRecipe::DEFAULT
    })
}

impl EffectBehavior for Magma2 {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let mut operations = Vec::new();
        if age == 0 {
            operations.push(EffectOperation::CaptureAnchor {
                slot: AnchorSlot(ORIGIN),
                anchor: EffectAnchor::source(PointSelection::Attachment(8)),
            });
            operations.push(EffectOperation::sound(SoundRecipe::at(
                0x165,
                EffectAnchor::source(PointSelection::Attachment(8)),
            )));
            operations.push(EffectOperation::Mesh(overlay()));
        }
        // The focus offset of age a reaches the view on tick a + 1.
        if age == 1 {
            operations.push(EffectOperation::Camera(CameraRecipe::focus_alternating(
                OWNER_TICKS as u16,
                -0.64,
            )));
        }
        // A drop moves on its birth tick before it draws, so it starts on the next tick.
        operations.append(&mut self.pending);
        if age < EMITTER_TICKS {
            let emitter = age as i32;
            let attempts = (60 - emitter) / 5 + 1;
            let mut placement = IVec3::ZERO;
            for _ in 0..attempts {
                let angle = context.random.random_range(0..4096);
                let radius = context.random.random_range(0..200);
                let velocity = IVec3::new(
                    TRIG.cos(Angle(angle)).mul(radius),
                    TRIG.sin(Angle(emitter << 10)).mul(20) - 350 + 2 * emitter,
                    TRIG.sin(Angle(angle)).mul(radius),
                );
                let scale = 0x1800 - 30 * emitter + 0x200 * context.random.random_range(0..4);
                self.pending.push(drop(placement, velocity, scale));
                // The next drop of this tick starts at this drop's velocity angle and radius.
                placement = IVec3::new(
                    TRIG.cos(Angle(angle)).mul(radius),
                    0,
                    TRIG.sin(Angle(angle)).mul(radius),
                );
            }
        }
        if age == REVEAL_AGE {
            context.reveal_recipients()?;
        }
        let mut root = context.branch(None, 0);
        root.start_all(operations)?;
        Ok(Flow::until(age + 1 >= OWNER_TICKS))
    }
}
