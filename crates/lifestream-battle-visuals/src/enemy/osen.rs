//! Defines OSEN's polluted wave that flows from the acting enemy over the recipients.
//!
//! [`Osen`] runs a timeline for all recipients together. Twelve whisker sprites
//! with wavy strips travel from the acting enemy toward the recipients' center,
//! a rotating mesh and a center sprite flare up, and bursts cover each recipient.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Saves the world origin frame and plays sound `0xba`. |
//! | 0..=11 | Starts a `HIGE` whisker sprite with its strip at the acting enemy each tick; each travels for 35 ticks. |
//! | 30 | Starts the `OSEN` center sprite at native `(0, 0, 2000)` for 60 ticks and the `OKURI2` mesh at native `(0, -400, 8000)` for 50 ticks. |
//! | 31..=39 | Starts a `BAKU1` burst and a `JO_C01` hit near each recipient each tick. |
//! | 80 | Reveals every recipient's result. |
//! | 100 | Returns. |
//!
//! # Whiskers and strips
//!
//! The whiskers start at the acting enemy's attachment selector 9. A whisker
//! moves by `trunc((center - source) / 30)` native units per tick
//! plus an 80-unit offset at a random angle in the plane across the
//! source-to-center bearing. It cycles the eight `HIGE` groups at Q12 scale
//! `0x1800`. Its tint is `12 * I` and its strip's tint is `4 * I`, where
//! `I = 8` through tick 26 and `I = 35 - tick` after it; 128 is the
//! unmodified texture color.
//!
//! The strip faces the camera at the whisker and uses the same Q12 scale. It
//! is a textured band of eight quads, `1008` native units wide and `1016`
//! high, over U `128..255` and V `0..127` of the `osen_a02` page. Row boundary
//! `r` (0 at the top) lies at V `floor(127 * r / 8)` texels and native local
//! Y `8 * (floor(127 * r / 8) - 63)`. It shifts along X by
//! `8 * ((sin(phase + 800 * r) * 8) >> 12)` native units, with Q12 angles. The
//! phase starts at `0x32` and rises by `0x100` per tick.
//!

use crate::native::{native_vec, velocity_vec, world_vec};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::{angular_rate, euler_xyz};
use lifestream_battle::authoring::{
    asset::{
        EffectAsset, MeshSource, QuadSource, QuadWave, SpriteFrames, SpriteSource, SpriteTextures,
        TextureSource,
    },
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorSlot, AnchorSource, EffectAnchor, EffectOperation, FrameHeading, FrameRecipe,
        FrameSlot, MeshAnimation, MeshAssetId, MeshMotion, MeshRecipe, MeshSample, MeshTexture,
        ParticleDistribution, ParticleRecipe, PointSelection, SoundRecipe, SpriteAngle,
        SpriteAssetId, SpriteChoice, SpriteColor, SpritePlayback, SpriteRecipe, SpriteRotation,
        SpriteScale, TextureAssetId, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    wave::StripWave,
    BATTLE_SCALE,
};
use lifestream_render::model::ModelDepth;

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::sync::Arc;

/// Declares OSEN's mesh, sprite banks and dispatch entry.
pub(crate) static OSEN: EffectScript = EffectScript {
    name: "osen",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            // Native descriptor multiplier 25 precedes world-unit conversion.
            scale: 25.0,
            // Two of the four textures lie in the battle root.
            texture_directory: Some("ff7/data/battle"),
            cull: false,
            ..MeshSource::new(
                0,
                "ff7/data/battle/special/osen/okuri2.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        bank(WHISKER, "ff7/data/battle/hige.s", OSEN_A02, 4, 8),
        bank(CENTER, "ff7/data/battle/osen.s", OSEN_A01, 1, 1),
        bank(
            BURST,
            "ff7/data/battle/special/osen/baku1.s",
            OSEN_A03,
            2,
            16,
        ),
        // The hit table has no texture of its own and draws from the hitmark page.
        bank(
            HIT,
            "ff7/data/battle/special/osen/jo_c01.s",
            "ff7/data/battle/seffect3.tex",
            HIT_PALETTE,
            8,
        ),
        // The band spans native 8 * 126 by 8 * 127 units in mesh-local Bevy units at the battle scale.
        EffectAsset::Quad(QuadSource {
            asset: STRIP,
            size: Vec2::new(1008.0 * BATTLE_SCALE, 1016.0 * BATTLE_SCALE),
            uv: Rect {
                min: Vec2::new(128.0 / 256.0, 0.0),
                max: Vec2::new(255.0 / 256.0, 127.0 / 256.0),
            },
            cells: UVec2::new(1, 8),
            // Weight one shifts a boundary by up to 64 native units in steps of 8;
            // the phase rises by 800 Q12 turns per boundary.
            wave: Some(QuadWave::StripRows {
                wave: StripWave {
                    amplitude: 64.0 * BATTLE_SCALE,
                    step: 800.0 * Angle::RADIANS_PER_UNIT,
                    quantum: 8.0 * BATTLE_SCALE,
                    bias: 0.0,
                },
                rows: &STRIP_ROWS,
            }),
            blend: EffectBlend::Additive,
            depth: ModelDepth::Automatic,
        }),
        EffectAsset::Texture(TextureSource {
            asset: STRIP_TEXTURE,
            texture: OSEN_A02,
            palette: STRIP_PALETTE,
        }),
    ],
    entries: &EffectScriptEntry::start(&Osen {
        velocity: Vec3::ZERO,
        heading: 0.0,
    }),
};

/// Lists the strip's row boundaries as fractions of its 127-texel height:
/// boundary `r` lies at `floor(127 * r / 8)` texels, which is also its native
/// local Y `8 * (floor(127 * r / 8) - 63)`.
static STRIP_ROWS: [f32; 9] = [
    0.0,
    15.0 / 127.0,
    31.0 / 127.0,
    47.0 / 127.0,
    63.0 / 127.0,
    79.0 / 127.0,
    95.0 / 127.0,
    111.0 / 127.0,
    1.0,
];

/// Names the whisker and strip texture page.
const OSEN_A02: &str = "ff7/data/battle/osen_a02.tex";

/// Names the center sprite texture page.
const OSEN_A01: &str = "ff7/data/battle/osen_a01.tex";

/// Names the burst texture page.
const OSEN_A03: &str = "ff7/data/battle/osen_a03.tex";

/// Declares a sprite bank of `frames` groups with its texture and palette row.
const fn bank(
    asset: SpriteAssetId,
    table: &'static str,
    texture: &'static str,
    palette: u8,
    frames: usize,
) -> EffectAsset {
    EffectAsset::Sprite(SpriteSource {
        palette,
        ..SpriteSource::new(
            asset.0,
            table,
            SpriteTextures::Single(texture),
            SpriteFrames::Range {
                start: 0,
                end: frames,
            },
            EffectBlend::Additive,
        )
    })
}

/// Lists the center sprite tints in tick order: raw `6 * I`, where `I`
/// counts 1..=16 over ticks 0..=15, holds 16, then falls 15..=2 over ticks 46..=59.
static CENTER_COLORS: [Vec4; CENTER_TICKS as usize] = center_colors();

/// Builds [`CENTER_COLORS`].
const fn center_colors() -> [Vec4; CENTER_TICKS as usize] {
    let mut colors = [Vec4::ZERO; CENTER_TICKS as usize];
    let mut tick = 0;
    while tick < CENTER_TICKS {
        let intensity = if tick < 16 {
            tick + 1
        } else if tick < 46 {
            16
        } else {
            61 - tick
        };
        let gray = color::modulation((6 * intensity) as i32);
        colors[tick as usize] = Vec4::new(gray, gray, gray, 1.0);
        tick += 1;
    }
    colors
}

/// Plays the whiskers, center flare, recipient bursts and result reveals.
#[derive(Clone, Copy)]
struct Osen {
    /// Whisker velocity toward the recipients' center in native units per tick, set at age zero.
    velocity: Vec3,
    /// Native source-to-center bearing in radians, set at age zero.
    heading: f32,
}

/// Identifies the mesh asset.
const MESH: MeshAssetId = MeshAssetId(0);

/// Identifies the whisker bank; packed palette rows 484 minus the palette origin 480.
const WHISKER: SpriteAssetId = SpriteAssetId(0);

/// Identifies the center bank; packed palette rows 481 minus the palette origin 480.
const CENTER: SpriteAssetId = SpriteAssetId(1);

/// Identifies the burst bank; packed palette rows 482 minus the palette origin 480.
const BURST: SpriteAssetId = SpriteAssetId(2);

/// Identifies the recipient hit bank.
const HIT: SpriteAssetId = SpriteAssetId(3);

/// Identifies the strip band.
const STRIP: MeshAssetId = MeshAssetId(1);

/// Identifies the strip texture page.
const STRIP_TEXTURE: TextureAssetId = TextureAssetId(0);

/// Defines the strip's first phase, `0x32` Q12 turns.
const STRIP_PHASE: u32 = 0x32;

/// Defines the strip's phase increase per tick, `0x100` Q12 turns.
const STRIP_PHASE_STEP: u32 = 0x100;

/// Defines the strip's center below the whisker: native Y `(-504 + 512) / 2 = 4`
/// at Q12 scale `0x1800` converts to Bevy Y `-0.06`.
const STRIP_CENTER: f32 = -4.0 * 1.5 * BATTLE_SCALE;

/// Selects the hit palette row: packed palette rows 504 minus the page's palette origin 480.
const HIT_PALETTE: u8 = 24;

/// Selects the strip palette row: packed palette word `0x78c8 >> 6 = 483` minus the palette origin 480.
const STRIP_PALETTE: usize = 3;

/// Selects the frame whose origin is the world origin.
const ORIGIN_FRAME: usize = 0;

/// Defines the number of whiskers, one per tick from age zero.
const WHISKERS: u32 = 12;

/// Defines a whisker's lifetime in ticks.
const WHISKER_TICKS: u16 = 35;

/// Defines the age that starts the center sprite and the mesh.
const CENTER_AGE: u32 = 30;

/// Defines the center sprite's lifetime in ticks.
const CENTER_TICKS: u32 = 60;

/// Defines the mesh's lifetime in ticks.
const MESH_TICKS: u32 = 50;

/// Defines the age that reveals the results.
const REVEAL_AGE: u32 = 80;

/// Defines the age at which the effect returns.
const END_AGE: u32 = 100;

/// Returns a whisker or strip tint that holds raw `scale * 8` and fades after tick 26.
///
/// `scale` is the native tint multiplier of the intensity `I`.
fn fading(scale: i32) -> SpriteColor {
    // I = 8 through tick 26, then 35 - tick reaches 1 at tick 34.
    SpriteColor::Fade {
        from: Vec3::splat(color::modulation(scale * 8)).extend(1.0),
        to: Vec3::splat(color::modulation(scale)).extend(1.0),
        start: 26,
        end: 34,
    }
}

impl EffectBehavior for Osen {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            let points = context
                .recipient_points
                .iter()
                .flatten()
                .map(|point| point.position)
                .collect::<Vec<_>>();
            if let Some(source) = context
                .source
                .as_ref()
                .and_then(|source| source.attachments.get(9).cloned().flatten())
            {
                if !points.is_empty() {
                    let center = points.iter().sum::<Vec3>() / points.len() as f32;
                    let difference = native_vec(center) - native_vec(source);
                    self.velocity = (difference / 30.0).trunc();
                    self.heading = difference.x.atan2(difference.z);
                }
            }
            let mut root = context.branch(None, 0);
            root.start(EffectOperation::sound(SoundRecipe::at(
                0xba,
                EffectAnchor::source(PointSelection::Attachment(0)),
            )))?;
            // A zero projection mask places the frame at the world origin.
            root.start(EffectOperation::CaptureFrame(FrameRecipe {
                slot: FrameSlot(ORIGIN_FRAME),
                origin: EffectAnchor::source(PointSelection::Attachment(0)),
                axes: Vec3::ZERO,
                heading: FrameHeading::Direction(Vec3::Z),
                offset: Vec3::ZERO,
                reach: None,
                floor: false,
            }))?;
        }
        if age < WHISKERS {
            let angle = context.random.random_range(0..4096) as f32 * Angle::RADIANS_PER_UNIT;
            // The offset `(cos, sin, 0) * 80 >> 12` lies in the native X/Y plane and turns
            // with the bearing about native Y.
            let offset = Quat::from_rotation_y(self.heading)
                * Vec3::new(
                    (angle.cos() * 80.0).floor(),
                    (angle.sin() * 80.0).floor(),
                    0.0,
                );
            // Native units per tick convert to world units per second.
            let velocity = velocity_vec(self.velocity + offset);
            let mut root = context.branch(None, 0);
            let source = EffectAnchor::source(PointSelection::Attachment(9)).unshifted();
            root.start(EffectOperation::ParticleBurst(ParticleRecipe {
                sprite: SpriteRecipe {
                    anchor: source.clone(),
                    assets: SpriteChoice::Fixed(WHISKER),
                    palettes: SpriteChoice::Fixed(4),
                    playback: SpritePlayback::Cycle {
                        ticks: WHISKER_TICKS,
                    },
                    color: fading(12),
                    // Native Q12 scale 0x1800 is 1.5.
                    scale: SpriteScale::uniform(1.5),
                    ..SpriteRecipe::DEFAULT
                },
                distribution: ParticleDistribution::Independent {
                    position: VectorSpread::Fixed { value: Vec3::ZERO },
                    velocity: VectorSpread::Fixed { value: velocity },
                },
                ..ParticleRecipe::DEFAULT
            }))?;
            // The strip follows the whisker: the particle moves by the native
            // velocity once per tick, in Bevy axes at the battle scale.
            let step = world_vec(self.velocity + offset);
            let slot = AnchorSlot(age as usize);
            root.start(EffectOperation::CapturePath {
                slot,
                origin: source,
                offsets: (0..WHISKER_TICKS)
                    .map(|tick| step * f32::from(tick))
                    .collect(),
            })?;
            root.start(EffectOperation::Mesh(MeshRecipe {
                mesh: STRIP,
                texture: MeshTexture::Image(STRIP_TEXTURE),
                anchor: EffectAnchor {
                    source: AnchorSource::Path(slot),
                    ..EffectAnchor::default()
                },
                motion: Some(MeshMotion::Camera),
                animation: MeshAnimation::Samples(strip()),
                ..MeshRecipe::DEFAULT
            }))?;
        }
        if age == CENTER_AGE {
            let mut root = context.branch(None, 0);
            root.start(EffectOperation::Sprite(SpriteRecipe {
                anchor: EffectAnchor::frame(ORIGIN_FRAME, world_vec(Vec3::new(0.0, 0.0, 2000.0)))
                    .unshifted(),
                assets: SpriteChoice::Fixed(CENTER),
                palettes: SpriteChoice::Fixed(1),
                playback: SpritePlayback::Hold {
                    frame: SpriteChoice::Fixed(0),
                    ticks: CENTER_TICKS as u16,
                },
                color: SpriteColor::Steps(&CENTER_COLORS),
                // Native roll 0x10 per tick.
                rotation: SpriteRotation {
                    phase: SpriteAngle::Fixed { angle: 0.0 },
                    speed: angular_rate(16.0),
                },
                ..SpriteRecipe::DEFAULT
            }))?;
            root.start(EffectOperation::Mesh(MeshRecipe {
                anchor: EffectAnchor::frame(
                    ORIGIN_FRAME,
                    world_vec(Vec3::new(0.0, -400.0, 8000.0)),
                ),
                mesh: MESH,
                animation: MeshAnimation::Samples(mesh()),
                ..MeshRecipe::DEFAULT
            }))?;
        }
        if (31..40).contains(&age) {
            for recipient in 0..context.recipients {
                let mut branch = context.branch(Some(recipient), 0);
                for (asset, palette, extent, scale) in
                    [(BURST, 2, 400.0, 2.0), (HIT, HIT_PALETTE, 600.0, 1.0)]
                {
                    // Native offsets [-extent, extent - 1] per axis become world units at 0.01, with Y and Z negated.
                    let low = extent * BATTLE_SCALE;
                    let high = (extent - 1.0) * BATTLE_SCALE;
                    branch.start(EffectOperation::ParticleBurst(ParticleRecipe {
                        sprite: SpriteRecipe {
                            anchor: EffectAnchor::recipient(PointSelection::Attachment(0))
                                .unshifted(),
                            assets: SpriteChoice::Fixed(asset),
                            palettes: SpriteChoice::Fixed(palette),
                            scale: SpriteScale::uniform(scale),
                            ..SpriteRecipe::DEFAULT
                        },
                        distribution: ParticleDistribution::Independent {
                            position: VectorSpread::BoxRange {
                                min: Vec3::new(-low, -high, -high),
                                max: Vec3::new(high, low, low),
                            },
                            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
                        },
                        ..ParticleRecipe::DEFAULT
                    }))?;
                }
            }
        }
        if age == REVEAL_AGE {
            for recipient in 0..context.recipients {
                context
                    .branch(Some(recipient), 0)
                    .start(EffectOperation::RevealRecipient)?;
            }
        }
        Ok(Flow::until(age + 1 >= END_AGE))
    }
}

/// Returns the strip samples in camera axes over the whisker's lifetime.
///
/// The tint is raw `4 * I`.
fn strip() -> Arc<[MeshSample]> {
    (0..u32::from(WHISKER_TICKS))
        .map(|tick| {
            let intensity = if tick <= 26 { 8 } else { 35 - tick };
            MeshSample {
                transform: Transform {
                    translation: Vec3::new(0.0, STRIP_CENTER, 0.0),
                    // Native Q12 scale 0x1800 is 1.5.
                    scale: Vec3::splat(1.5),
                    ..Transform::IDENTITY
                },
                display_mix: color::keep(color::modulation((4 * intensity) as i32)),
                shape: 1.0,
                phase: (STRIP_PHASE + STRIP_PHASE_STEP * tick) as f32 * Angle::RADIANS_PER_UNIT,
                ..MeshSample::IDENTITY
            }
        })
        .collect()
}

/// Returns the mesh poses relative to its anchor in Bevy world units.
///
/// Native Euler angles are `(0x420, 16 * tick, 0)` and the Q12 scale is
/// `0x2000 + 300 * tick`. The brightness `I / 8` uses `I = tick` over ticks
/// 0..=8, 8 through tick 43 and `51 - tick` after it.
fn mesh() -> Arc<[MeshSample]> {
    (0..MESH_TICKS)
        .map(|tick| {
            let intensity = match tick {
                0..=8 => tick,
                9..=43 => 8,
                _ => 51 - tick,
            };
            MeshSample {
                transform: Transform {
                    rotation: euler_xyz(IVec3::new(0x420, 16 * tick as i32, 0)),
                    scale: Vec3::splat(Q12((0x2000 + 300 * tick) as i32).to_f32()),
                    ..Transform::IDENTITY
                },
                display_mix: Vec4::new(0.0, 0.0, 0.0, 1.0 - intensity as f32 / 8.0),
                ..MeshSample::IDENTITY
            }
        })
        .collect()
}
