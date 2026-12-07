//! Defines Death Force's wavering screen image, turning light and sparkles at the recipient.
//!
//! [`DeathForce`] draws the 166 by 166 pixel `DETHFO_1` image additively at
//! logical viewport X 77..243 and Y 0..166 as 166 strips two rows high; each
//! strip starts one row below the previous one, so inner rows draw twice. A
//! sine wave shifts each strip horizontally while the image appears and
//! vanishes. The arena darkens toward black. The `LIGHT1` mesh turns at the
//! first recipient's first attachment point and starts four `SEFFECT1`
//! sparkles per frame around it.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0x169` at the recipients' center; saves the recipient point; starts the image strips and the arena fade. |
//! | 0..=20 | The strips waver with amplitude `cos(age * 0x33) * 128 >> 12` logical pixels. |
//! | 21 | Starts the light for 25 frames. |
//! | 21..=40 | Starts four sparkles for 8 frames on each age. |
//! | 50..=70 | The strips waver with amplitude `sin((age - 50) * 0x33) * 256 >> 12`. |
//! | 55 | Reveals every result. |
//! | 71 | Returns after the strips draw their last frame on age 70. |

mod data;

use crate::native::world;
use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::color;
use lifestream_battle::authoring::recipe::StageRamp;
use lifestream_battle::authoring::rotation::euler_xyz;
use lifestream_battle::authoring::{
    asset::{AtlasSource, AtlasVariant, EffectAsset, MeshSource, QuadSource, TextureSource},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorRadial, AnchorSlot, ArenaFadeRecipe, ArenaTarget, EffectAnchor, EffectOperation,
        MeshAnimation, MeshAssetId, MeshMotion, MeshRecipe, MeshSample, MeshTexture,
        ParticleDistribution, ParticleRecipe, PointSelection, ScreenOrigin, SoundPlacement,
        SoundRecipe, SpriteAssetId, SpriteChoice, SpriteColor, SpritePlayback, SpriteRecipe,
        SpriteScale, TextureAssetId, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};
use lifestream_fixed::{Angle, Trig, Q12};
use lifestream_render::model::ModelDepth;

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;
use std::borrow::Cow;

/// Declares the image strip, its texture, the light mesh, the sparkle atlas and the dispatch entry.
pub(crate) static DEATH_FORCE: EffectScript = EffectScript {
    name: "death-force",
    assets: &[
        // Each strip is 166 by 2 logical pixels and samples rows 0..2 of the
        // 256-pixel texture; strips shift their rows with a texture offset.
        EffectAsset::Quad(QuadSource {
            asset: STRIP,
            size: Vec2::new(166.0, 2.0),
            uv: Rect {
                min: Vec2::ZERO,
                max: Vec2::new(166.0 / 256.0, 2.0 / 256.0),
            },
            cells: UVec2::ONE,
            wave: None,
            blend: EffectBlend::Additive,
            depth: ModelDepth::Overlay,
        }),
        EffectAsset::Texture(TextureSource {
            asset: TextureAssetId(0),
            texture: "ff7/data/battle/dethfo_1.tex",
            palette: 0,
        }),
        EffectAsset::Mesh(MeshSource {
            // Native descriptor multiplier 50 precedes world-unit conversion.
            scale: 50.0,
            ..MeshSource::new(
                LIGHT.0,
                "ff7/data/battle/light1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Atlas(AtlasSource {
            texture: "ff7/data/battle/seffect1.tex",
            blend: EffectBlend::Additive,
            depth: ModelDepth::Automatic,
            // Native corner (-16, -16) and extent 31 multiply by 8 * 0.01.
            origin: Vec2::new(-1.28, 1.28),
            size: Vec2::splat(2.48),
            uv_size: Vec2::new(30.0, 30.0),
            variants: &[AtlasVariant {
                asset: SpriteAssetId(0),
                frames: &[[0, 32]],
            }],
            palettes: &[0],
        }),
    ],
    entries: &EffectScriptEntry::start(&DeathForce { radius: 0 }),
};

/// Plays the image, light and sparkles at the first recipient, then reveals every result.
///
/// Action bindings must supply at least one result recipient with an attachment.
#[derive(Clone, Copy)]
struct DeathForce {
    /// Effect radius `r` in native units, captured on age 0.
    radius: i32,
}

/// Defines the image strip mesh.
const STRIP: MeshAssetId = MeshAssetId(0);

/// Defines the light mesh.
const LIGHT: MeshAssetId = MeshAssetId(1);

/// Defines the recipient branch that owns the saved point.
const RECIPIENT: usize = 0;

/// Defines the slot of the recipient's first attachment point.
const CENTER: usize = 0;

/// Defines the number of image strips, one per texture row.
const STRIPS: i32 = 166;

/// Defines the strip display duration in battle frames: strips draw ages 0..=70.
const STRIP_TICKS: i32 = 71;

/// Defines the age that starts the light.
const LIGHT_AGE: u32 = 21;

/// Defines the light display duration in battle frames: the light draws ages 0..=24.
const LIGHT_TICKS: i32 = 25;

/// Defines the number of light ages that start sparkles: light ages 0..=19.
const SPARKLE_AGES: u32 = 20;

/// Defines the sparkle display duration in battle frames: sparkles draw ages 0..=7.
const SPARKLE_TICKS: usize = 8;

/// Defines the age that reveals the results.
const REVEAL_AGE: u32 = 55;

/// Defines the return age.
const RETURN_AGE: u32 = 71;

/// Returns the sparkle colors: the first raw channel is `age << 5` and the others stay 128.
///
/// Rendering doubles raw channels and saturates them at 255, so 128 displays as 255.
const fn sparkle_colors() -> [Vec4; SPARKLE_TICKS] {
    let mut colors = [Vec4::ONE; SPARKLE_TICKS];
    let mut age = 0;
    while age < SPARKLE_TICKS {
        colors[age] = Vec4::new(color::modulation(age as i32 * 32), 1.0, 1.0, 1.0);
        age += 1;
    }
    colors
}

/// Lists the sparkle colors in sparkle age order.
static SPARKLE_COLORS: [Vec4; SPARKLE_TICKS] = sparkle_colors();

/// Returns the Q12 sine of a native angle from the quarter-wave lookup.
///
/// The angle wraps to `0..0x1000`; each quadrant mirrors or negates
/// [`data::QUARTER_SINE`].
fn table_sine(angle: i32) -> i32 {
    let angle = angle & 0xfff;
    let (index, sign) = match angle {
        0..0x400 => (angle, 1),
        0x400..0x800 => (0x800 - angle, 1),
        0x800..0xc00 => (angle - 0x800, -1),
        _ => (0x1000 - angle, -1),
    };
    // The masked angle keeps every index in 0..=0x400, inside the 1025-entry table.
    sign * data::QUARTER_SINE
        .get(index as usize)
        .map_or(0, |value| i32::from(value[0]))
}

/// Returns the strip wave amplitude on `age` in logical pixels.
fn amplitude(age: i32) -> i32 {
    match age {
        // cos(x) = sin(x + 0x400).
        0..21 => Trig::F32Round.sin(Angle(age * 0x33 + 0x400)).mul(0x80),
        21..50 => 0,
        _ => Trig::F32Round.sin(Angle((age - 50) * 0x33)).mul(0x100),
    }
}

/// Returns the raw strip intensity on `age`: `age * 8` before 16, 128 through 57,
/// then `128 - (age - 58) * 10`.
fn intensity(age: i32) -> i32 {
    match age {
        0..16 => age * 8,
        16..58 => 128,
        _ => 128 - (age - 58) * 10,
    }
}

/// Darkens the stage to Q12 `0xc00` in twelve frames, holds and lightens it from age 62 by `0x180` per frame.
const DARKNESS: StageRamp = StageRamp {
    delay: 0,
    rise_step: 256 << 16,
    rise_frames: 12,
    hold: 0xc00,
    fall_age: 62,
    fall_from: 0xc00 << 16,
    fall_step: 0x180 << 16,
};

/// Builds the strip for texture row `row`.
///
/// Its horizontal shift is `amplitude * sin(age * 128 + row * 32) >> 12` logical
/// pixels, with the sine from [`table_sine`].
fn strip(row: i32) -> EffectOperation {
    let samples = (0..STRIP_TICKS)
        .map(|age| {
            let shift = Q12(amplitude(age)).mul(table_sine(age * 128 + row * 32));
            MeshSample {
                transform: Transform::from_xyz(shift as f32, 0.0, 0.0),
                display_mix: color::keep(color::modulation(intensity(age))),
                texture_offset: Vec2::new(0.0, row as f32 / 256.0),
                ..MeshSample::IDENTITY
            }
        })
        .collect::<Vec<_>>();
    // The strip's top-left corner is logical (77, row); the quad is centered.
    EffectOperation::Mesh(MeshRecipe {
        mesh: STRIP,
        texture: MeshTexture::Image(TextureAssetId(0)),
        motion: Some(MeshMotion::Screen(ScreenOrigin::Fixed(Vec2::new(
            77.0 + 83.0,
            row as f32 + 1.0,
        )))),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}

impl DeathForce {
    /// Builds the turning light at the saved point.
    ///
    /// The angles grow by native `(0x84, 0x30, -0x52)` per frame and the Q12
    /// scale is `trunc(r * 4096 / 800)`. The Q12 black mix is `0x1000 - age * 0x200`
    /// before age 8, zero through age 15, then `(age - 16) * 0x200`.
    fn light(&self) -> EffectOperation {
        let scale = Q12::ratio(self.radius, 800).to_f32();
        let samples = (0..LIGHT_TICKS)
            .map(|age| {
                let mix = match age {
                    0..8 => 0x1000 - age * 0x200,
                    8..16 => 0,
                    _ => (age - 16) * 0x200,
                };
                MeshSample {
                    transform: Transform {
                        translation: Vec3::ZERO,
                        rotation: euler_xyz(IVec3::new(0x84, 0x30, -0x52) * age),
                        scale: Vec3::splat(scale),
                    },
                    display_mix: Vec4::new(0.0, 0.0, 0.0, Q12(mix).to_f32()),
                    ..MeshSample::IDENTITY
                }
            })
            .collect::<Vec<_>>();
        EffectOperation::Mesh(MeshRecipe {
            mesh: LIGHT,
            anchor: EffectAnchor::saved(CENTER),
            animation: MeshAnimation::Samples(samples.into()),
            ..MeshRecipe::DEFAULT
        })
    }

    /// Builds a sparkle at a random point within `r` native units of the saved point.
    fn sparkle(&self, context: &mut EffectContext) -> EffectOperation {
        let radius = self.radius;
        // Each native axis adds random % 2r - r.
        let offset = IVec3::new(
            context.random.random_range(0..radius * 2) - radius,
            context.random.random_range(0..radius * 2) - radius,
            context.random.random_range(0..radius * 2) - radius,
        );
        let position = world(offset);
        // The Q12 scale is trunc(r * 4096 / 350) * ((random & 0xfff) + 0x800) >> 12.
        let scale = Q12::ratio(radius, 350).mul(context.random.random_range(0..0x1000) + 0x800);
        EffectOperation::ParticleBurst(ParticleRecipe {
            sprite: SpriteRecipe {
                playback: SpritePlayback::Hold {
                    frame: SpriteChoice::Fixed(0),
                    ticks: SPARKLE_TICKS as u16,
                },
                color: SpriteColor::Steps(&SPARKLE_COLORS),
                // The sparkle sits scale >> 4 native units toward the camera.
                anchor: EffectAnchor {
                    radial: AnchorRadial::Fixed {
                        distance: -((scale >> 4) as f32) * BATTLE_SCALE,
                    },
                    ..EffectAnchor::saved(CENTER)
                },
                scale: SpriteScale::uniform(Q12(scale).to_f32()),
                ..SpriteRecipe::DEFAULT
            },
            distribution: ParticleDistribution::Independent {
                position: VectorSpread::Fixed { value: position },
                velocity: VectorSpread::Fixed { value: Vec3::ZERO },
            },
            ..ParticleRecipe::DEFAULT
        })
    }
}

impl EffectBehavior for DeathForce {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let mut operations = Vec::new();
        if age == 0 {
            let recipient = context
                .recipient_points
                .get(RECIPIENT)
                .cloned()
                .flatten()
                .context("death force requires the recipient's attachment")?;
            // Native radius min(size + 384, 1900); the extent converts back from Bevy units.
            self.radius = ((recipient.extent / BATTLE_SCALE) as i32 + 384).clamp(1, 1900);
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe {
                    sound: 0x169,
                    placement: SoundPlacement::Recipients,
                }))?;
            operations.push(EffectOperation::CaptureAnchor {
                slot: AnchorSlot(CENTER),
                anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
            });
            operations.push(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(DARKNESS.weights(RETURN_AGE)),
                    color: Vec3::ZERO,
                },
                target: ArenaTarget::Mix,
            });
            operations.extend((0..STRIPS).map(strip));
        }
        if age == LIGHT_AGE {
            operations.push(self.light());
        }
        if (LIGHT_AGE..LIGHT_AGE + SPARKLE_AGES).contains(&age) {
            for _ in 0..4 {
                operations.push(self.sparkle(context));
            }
        }
        let mut branch = context.branch(Some(RECIPIENT), 0);
        branch.start_all(operations)?;
        if age == REVEAL_AGE {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age >= RETURN_AGE))
    }
}
