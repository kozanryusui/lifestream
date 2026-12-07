//! Defines Odin's Steel-bladed Sword: the moonlit ride, the slashes and the split targets.
//!
//! [`OdinSword`] blacks out the arena behind a sky and moon, rides the summon
//! model down from the sky, slashes three times with blade trails, then splits
//! the image of each result recipient in turn before the model rides off.
//! Runtime controllers own the model, sprites, trails, captures and arena fade.
//!
//! # Timeline
//!
//! `D` is 15 ticks per result recipient.
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Captures frame 0; blacks out the arena over ten ticks. |
//! | 9 | Starts the sky camera; hides the stage through 169. |
//! | 10 | Shows the sky and moon through 169. |
//! | 83 | Starts Odin hidden and his stream, so that his points publish at 84. |
//! | 84..=143 | Shows Odin as a black silhouette at an eighth of his size above the rock. |
//! | 85 | Shows the rock and the mist through 144. |
//! | 144 | Shows Odin at full size and color; the camera follows him until 203. |
//! | 144..=258 | Draws the additive blade at model point 0x12; it pulses between full and half brightness while Odin moves. |
//! | 169..=183 | Three smoke puffs per tick leave random points of Odin's body. |
//! | 170 | Clears the black arena over 35 ticks. |
//! | 214, 229, 244 | Slashes with a blade trail; nine blade snapshots, one per tick, stay where the blade was and darken over up to nine ticks. |
//! | 215, 230, 245 | Sounds. |
//! | 223, 238, 253 | Flashes the arena and blinks the enemies for six ticks. |
//! | 259 + 15i | Frames recipient i from a random turn at 20 times its size. A recipient that the attack hits plays sound `0x1a3` on channel 1; three ticks later its image splits and its result reveals, and the next tick hides the recipient without a death fade. Other recipients reveal at once and do not split. |
//! | 259 | Hides Odin and the blade through 258 + D. |
//! | 259 + D | Odin rides off with the blade and fades through 273 + D. |
//! | 260 + D..=273 + D | Draws the ground shadow below the ride-off. |
//! | 275 + D | Returns. |
//!
//! # Differences
//!
//! - The recipient camera turn and the smoke points, offsets and sizes draw
//!   from the invocation's random stream (randomness details).

mod data;

use super::{heading, Summon};
use crate::native::world_vec;
use lifestream_battle::authoring::{color, BATTLE_SCALE};
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{
        EffectAsset, LmdGeometry, LmdSource, MeshSource, ModelSource, QuadSource, SpriteFrames,
        SpriteSource, SpriteTextures,
    },
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        ActorLease, ActorLeaseKind, ActorVisibility, ActorVisibilityFade, ArenaFadeRecipe,
        ArenaTarget, CameraAttachment, CameraCommand, CameraMotion, CameraProgramRecipe,
        CameraProgramSource, CaptureRecipe, CaptureSlot, CaptureSubject, CaptureView,
        ContinuityKey, EffectAnchor, EffectOperation, FrameRecipe, MeshAnimation, MeshAssetId,
        MeshKeyframe, MeshMotion, MeshRecipe, MeshSample, MeshTexture, ModelAssetId, ModelGroups,
        ModelHide, ModelRecipe, ModelShade, ModelSlot, OverlayRamp, ParticleDistribution,
        ParticleRecipe, PointSelection, PointTracking, QuadTrailBuilder, QuadTrailFrame,
        QuadTrailRecipe, ScreenOrigin, SoundRecipe, SoundVoice, SpriteAssetId, SpriteChoice,
        SpriteColor, SpritePlayback, SpriteRecipe, SpriteScale, StageCoincident, StageSelection,
        TrailPoint, TrailQuad, TrailVertex, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    PointPose,
};
use lifestream_render::model::ModelDepth;

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::battle::CameraLane;
use rand::RngExt;
use std::{borrow::Cow, iter, num::NonZeroU8, sync::Arc};

/// Declares the Steel-bladed Sword entry, framed between the invocation and the source actor.
pub(crate) static ODIN_SWORD: EffectScript = EffectScript {
    name: "odin-sword",
    assets: OdinSword::ASSETS,
    entries: &EffectScriptEntry::start(&Summon::new(OdinSword { heading: 1.0 })),
};

/// Plays Odin's moonlit ride, blade trails and the split of each recipient.
///
/// Frame 0 projects the invocation onto the world Z axis, faces along the signed
/// world Z direction toward source actor 0 and moves 50 world units along that
/// heading. Every placement uses that frame.
#[derive(Clone, Copy)]
pub(crate) struct OdinSword {
    /// Invocation-owned world Z sign of frame forward, sampled at age 0 through [`heading`].
    pub heading: f32,
}

/// Identifies the `IWA` rock mesh.
const ROCK: usize = 0;
/// Identifies the upper half of a recipient image.
const UPPER: usize = 1;
/// Identifies the lower half of a recipient image.
const LOWER: usize = 2;
/// Identifies the compiled blade mesh.
const BLADE: usize = 3;
/// Identifies the `KAGE` ground shadow mesh.
const SHADOW: usize = 4;

/// Identifies the `SKY_2` sprite bank.
const SKY: usize = 0;
/// Identifies the `MOON_1` sprite bank.
const MOON: usize = 1;
/// Identifies the `KIRI_2` mist bank.
const MIST: usize = 2;
/// Identifies the `SMOKE` bank, drawn with the `SEFFECT1` page.
const SMOKE: usize = 3;

/// Selects the smoke palette row.
///
/// Group word bit `0x8000` replaces the table palette with request word
/// `0x200`, and `0x200 >> 6` selects row 8.
const SMOKE_PALETTE: u8 = 8;

/// Lists Odin's model points that emit smoke during the descent.
const SMOKE_POINTS: [usize; 6] = [0x16, 0x1a, 0x1e, 0x22, 0x2a, 0x2f];

impl OdinSword {
    /// Declares the summon model, rock mesh, image halves and sky, moon and mist banks.
    pub(crate) const ASSETS: &'static [EffectAsset] = &[
        EffectAsset::Model(ModelSource {
            asset: ModelAssetId(0),
            prefix: "ff7/data/battle/odin_zda",
        }),
        // Descriptor parameter 0xc8 selects the mesh multiplier 200.
        EffectAsset::Mesh(MeshSource {
            scale: 200.0,
            // The descriptor's geometry and texture live in the battle root.
            geometry_directory: Some("ff7/data/battle"),
            texture_directory: Some("ff7/data/battle"),
            ..MeshSource::new(
                ROCK,
                "ff7/data/battle/summon/odin2/iwa.rsd",
                MeshBlend::Source,
            )
        }),
        half(UPPER, true),
        half(LOWER, false),
        // Request flags 0x88 draw the Gouraud faces semi-transparently, which is additive.
        EffectAsset::Lmd(LmdSource {
            asset: MeshAssetId(BLADE),
            mesh: LmdGeometry::Table(&data::BLADE),
            uv_size: None,
            held_quads: 0,
            texture: None,
            shape: None,
            scale: 1.0,
            blend: EffectBlend::Additive,
            depth: ModelDepth::Automatic,
            palette: 0,
        }),
        EffectAsset::Shadow(MeshAssetId(SHADOW)),
        // The smoke table has no page; the stage's common effect page `SEFFECT1` supplies it.
        EffectAsset::Sprite(SpriteSource {
            palette: SMOKE_PALETTE,
            ..SpriteSource::new(
                SMOKE,
                "ff7/data/battle/summon/odin2/smoke.s",
                SpriteTextures::Single("ff7/data/battle/seffect1.tex"),
                SpriteFrames::Range { start: 0, end: 8 },
                EffectBlend::Additive,
            )
        }),
        EffectAsset::Sprite(SpriteSource::new(
            SKY,
            "ff7/data/battle/sky_2.s",
            SpriteTextures::Single("ff7/data/battle/sky_2.tex"),
            SpriteFrames::Range { start: 0, end: 1 },
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            MOON,
            "ff7/data/battle/moon_1.s",
            SpriteTextures::Single("ff7/data/battle/moon_1.tex"),
            SpriteFrames::Range { start: 0, end: 1 },
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            MIST,
            "ff7/data/battle/kiri_2.s",
            SpriteTextures::Single("ff7/data/battle/kiri_2.tex"),
            SpriteFrames::Range { start: 0, end: 1 },
            EffectBlend::Additive,
        )),
    ];
}

/// Declares a 128 x 64 logical-pixel half of a 128-pixel recipient image.
///
/// `upper` selects image rows 0..64; otherwise rows 64..128.
const fn half(asset: usize, upper: bool) -> EffectAsset {
    EffectAsset::Quad(QuadSource {
        asset: MeshAssetId(asset),
        size: Vec2::new(128.0, 64.0),
        uv: if upper {
            Rect {
                min: Vec2::ZERO,
                max: Vec2::new(1.0, 0.5),
            }
        } else {
            Rect {
                min: Vec2::new(0.0, 0.5),
                max: Vec2::ONE,
            }
        },
        cells: UVec2::ONE,
        wave: None,
        blend: EffectBlend::Opaque,
        depth: ModelDepth::Overlay,
    })
}

/// Defines frame 0's origin.
const FRAME: EffectAnchor = EffectAnchor::frame(0, Vec3::ZERO);

/// Selects the auxiliary model's placement, which attached camera lanes follow.
const RIDER: CameraAttachment = CameraAttachment {
    model: ModelSlot(0),
    point: PointPose::Placement,
};

/// Defines the sky camera from age 9 in frame-local Bevy axes.
///
/// Native `(x, y, z)` becomes Bevy `(x, -y, -z)` at scale 0.01.
const SKY_CAMERA: CameraProgramSource = CameraProgramSource {
    anchor: FRAME,
    follow: false,
    ticks: 135,
    commands: &[
        CameraCommand::focus(CameraMotion::Set(Vec3::new(24.0, 17.52, 50.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(24.0, 17.52, 9.04))),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 75,
            target: Vec3::new(0.0, 17.52, 50.0),
        }),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 75,
            target: Vec3::new(0.0, 17.52, 9.04),
        }),
        // Integer per-tick velocities end the 40-tick moves short of the authored
        // targets, at native focus (0, -1512, -5000) and eye (0, 568, 3176).
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 40,
            target: Vec3::new(0.0, 15.12, 50.0),
        }),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 40,
            target: Vec3::new(0.0, -5.68, -31.76),
        }),
        CameraCommand::focus(CameraMotion::Hold(20)),
        CameraCommand::eye(CameraMotion::Hold(20)),
        CameraCommand::End,
    ],
};

/// Defines the camera whose lanes follow Odin's placement from age 144.
///
/// Lane offsets turn with frame 0. The program ends before the slash camera
/// at 204, so it spans 60 ticks.
const RIDE_CAMERA: CameraProgramSource = CameraProgramSource {
    anchor: FRAME,
    follow: false,
    ticks: 60,
    commands: &[
        CameraCommand::Attach {
            lane: CameraLane::Focus,
            target: RIDER,
        },
        CameraCommand::Attach {
            lane: CameraLane::Eye,
            target: RIDER,
        },
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 10.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(0.0, 0.0, -50.0))),
        CameraCommand::focus(CameraMotion::Hold(25)),
        CameraCommand::eye(CameraMotion::Hold(25)),
        CameraCommand::focus(CameraMotion::Hold(35)),
        CameraCommand::eye(CameraMotion::Distance {
            ticks: 17,
            target: Vec3::new(-70.0, -30.0, -30.0),
        }),
        CameraCommand::eye(CameraMotion::Distance {
            ticks: 18,
            target: Vec3::new(-100.0, 30.0, 0.0),
        }),
        CameraCommand::End,
    ],
};

/// Defines the slash camera from age 204 in frame-local Bevy axes.
const SLASH_CAMERA: CameraProgramSource = CameraProgramSource {
    anchor: FRAME,
    follow: false,
    ticks: 55,
    commands: &[
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 20.0, -20.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(30.0, 35.0, 15.0))),
        CameraCommand::focus(CameraMotion::Hold(25)),
        CameraCommand::eye(CameraMotion::Hold(25)),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 20.0, -30.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(10.0, 70.0, 40.0))),
        CameraCommand::focus(CameraMotion::Hold(15)),
        CameraCommand::eye(CameraMotion::Hold(15)),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 20.0, -30.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(0.0, 0.0, -90.0))),
        CameraCommand::focus(CameraMotion::Hold(15)),
        CameraCommand::eye(CameraMotion::Hold(15)),
        CameraCommand::End,
    ],
};

/// Builds the camera that frames a recipient for its 15 ticks.
///
/// The focus stays on the recipient's first attachment, sampled at birth. The
/// eye sits at `offset` from it, in Bevy world axes and units.
fn target_camera(offset: Vec3) -> Result<CameraProgramRecipe> {
    CameraProgramRecipe::new(
        Arc::new([
            CameraCommand::focus(CameraMotion::Set(Vec3::ZERO)),
            CameraCommand::eye(CameraMotion::Set(offset)),
            CameraCommand::focus(CameraMotion::Hold(15)),
            CameraCommand::eye(CameraMotion::Hold(15)),
            CameraCommand::End,
        ]),
        EffectAnchor::recipient(PointSelection::Attachment(0)),
        false,
        15,
    )
}

/// Defines the closing camera from age 259 + D.
///
/// The focus follows Odin's placement; the eye stays in frame 0 at native
/// `(-500, -2000, -5000)`.
const CLOSING_CAMERA: CameraProgramSource = CameraProgramSource {
    anchor: FRAME,
    follow: false,
    ticks: 15,
    commands: &[
        CameraCommand::Attach {
            lane: CameraLane::Focus,
            target: RIDER,
        },
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 10.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-5.0, 20.0, 50.0))),
        CameraCommand::focus(CameraMotion::Hold(15)),
        CameraCommand::eye(CameraMotion::Hold(15)),
        CameraCommand::End,
    ],
};

/// Returns the arena darkening weight and color at age `age` with split duration `split`.
///
/// Stage fade `0x1000` rises over ten ticks and falls over 35 from age 170.
/// Each flash shows raw stage RGB 128 for six ticks, then fade `0x800` toward
/// black holds until age 259 + D.
fn darkness(age: u32, split: u32) -> (f32, Vec3) {
    let black = if age < 170 {
        ((age + 1) as f32 / 10.0).min(1.0)
    } else {
        (1.0 - (age - 169) as f32 / 35.0).max(0.0)
    };
    match age {
        _ if age >= 259 + split => (0.0, Vec3::ZERO),
        _ if age >= 223
            && [223, 238, 253]
                .iter()
                .any(|flash| (*flash..flash + 6).contains(&age)) =>
        {
            (1.0, Vec3::splat(color::flat(128)))
        }
        _ if age >= 229 => (color::stage_weight(0x800), Vec3::ZERO),
        _ => (black, Vec3::ZERO),
    }
}

/// Age at which Odin's model is born, hidden for its first tick.
const MODEL_BIRTH: u32 = 83;

/// Model ages from Odin's birth to the start of the ride at age 144.
const MODEL_BIRTH_TO_RIDE: u32 = 144 - MODEL_BIRTH;

/// Returns Odin's frame-local position at ride age `age`.
///
/// Ride age 0 is invocation age 143 and holds the position of age 144.
/// Native local positions convert to Bevy `(x, -y, -z) * 0.01`. The hidden
/// split phase keeps the position of age 258.
fn rider(age: u32, split: u32) -> Vec3 {
    let native = |y: f32, z: f32| world_vec(Vec3::new(0.0, y, z));
    let age = age + 143;
    match age {
        _ if age < 169 => native(-5000.0, -4500.0),
        _ if age < 204 => {
            // Velocity -150 grows by 5 after each update; Z adds 100 per update.
            let steps = (age - 168) as f32;
            let y = -5000.0 + steps * -150.0 + 5.0 * steps * (steps - 1.0) / 2.0;
            native(y, -4500.0 + 100.0 * steps)
        }
        _ if age < 229 => {
            // The reset and the first step happen in the same update.
            let steps = (age - 203).min(19) as f32;
            native(-300.0 + 15.0 * steps, -3000.0 + 300.0 * steps)
        }
        _ if age < 259 + split => {
            let steps = ((age.min(258) - 229) % 15 + 1).min(9) as f32;
            native(-150.0 + 15.0 * steps, 300.0 * steps)
        }
        _ => {
            let relative = age - 259 - split;
            // The first rise of 200 applies at relative age 0.
            let rise = (relative + 1).min(8) as f32;
            // From relative age 8 the Y velocity -500 grows by 50 after each update.
            let lift = relative.saturating_sub(8) as f32;
            let y = -1600.0 + 200.0 * rise - 500.0 * lift + 50.0 * lift * (lift - 1.0) / 2.0;
            native(y, 500.0 * (relative + 1) as f32)
        }
    }
}

/// Defines a sky, moon or mist sprite drawn for one tick.
///
/// The sprite continues the previous tick's sprite of continuity key `key`.
fn backdrop(
    key: u16,
    bank: usize,
    anchor: EffectAnchor,
    offset: Vec2,
    scale: Vec2,
    color: Vec4,
) -> ParticleRecipe {
    ParticleRecipe {
        sprite: SpriteRecipe {
            assets: SpriteChoice::Fixed(SpriteAssetId(bank)),
            playback: SpritePlayback::Hold {
                frame: SpriteChoice::Fixed(0),
                ticks: 1,
            },
            color: SpriteColor::Fixed { color },
            anchor,
            offset,
            scale: SpriteScale::Fixed { scale },
            ..SpriteRecipe::DEFAULT
        },
        continuity: Some(ContinuityKey(key)),
        ..ParticleRecipe::DEFAULT
    }
}

impl EffectBehavior for OdinSword {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            self.heading = heading(context);
        }
        // Each result recipient takes 15 ticks: D = 15 * count.
        let split = 15 * context.recipients as u32;
        let mut effect = context.branch(None, 0);
        let (weight, color) = darkness(age, split);
        if age < 260 + split {
            effect.start(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(vec![weight]),
                    color,
                },
                target: ArenaTarget::Mix,
            })?;
        }
        match age {
            0 => {
                // Native center offset 5000 converts to 50 world units along the captured heading.
                effect.start(EffectOperation::CaptureFrame(FrameRecipe::along_z(
                    0,
                    EffectAnchor::INVOCATION,
                    EffectAnchor::source(PointSelection::Index(0)),
                    50.0,
                )))?;
            }
            9 => {
                effect.start(EffectOperation::WordCamera(SKY_CAMERA.load()?))?;
                // Stage presentation bits hide the stage over ages 9..169.
                effect.start(EffectOperation::hidden_stage(161))?;
            }
            10 => {
                for sound in [569, 570, 571] {
                    effect.start(EffectOperation::Sound {
                        voice: SoundVoice::Group,
                        recipe: SoundRecipe::center(sound),
                    })?;
                }
            }
            85 => {
                // The blade draws from 85 with the point frame of the scaled model.
                effect.start(EffectOperation::Mesh(live_blade(85, 175, split)))?;
                effect.start(EffectOperation::Mesh(MeshRecipe {
                    mesh: MeshAssetId(ROCK),
                    // The static transform has Q12 scale 0x200 on every axis and native
                    // translation (0, 0, -2000), which converts to Bevy local (0, 0, 20).
                    anchor: EffectAnchor::frame(0, Vec3::new(0.0, 0.0, 20.0)),
                    animation: MeshAnimation::Samples(
                        vec![
                            MeshSample {
                                transform: Transform::from_scale(Vec3::splat(0.125)),
                                ..MeshSample::IDENTITY
                            };
                            60
                        ]
                        .into(),
                    ),
                    ..MeshRecipe::DEFAULT
                }))?;
            }
            // The model is born hidden one tick early so that its points publish at 84.
            MODEL_BIRTH => {
                effect.start(EffectOperation::Model(self.model(split)))?;
            }
            144 => {
                effect.start(EffectOperation::WordCamera(RIDE_CAMERA.load()?))?;
            }
            145 => {
                for sound in [572, 573, 574] {
                    effect.start(EffectOperation::Sound {
                        voice: SoundVoice::Group,
                        recipe: SoundRecipe::center(sound),
                    })?;
                }
            }
            204 => effect.start(EffectOperation::WordCamera(SLASH_CAMERA.load()?))?,
            215 | 230 | 245 => {
                for sound in [583, 584, 585] {
                    effect.start(EffectOperation::Sound {
                        voice: SoundVoice::Group,
                        recipe: SoundRecipe::center(sound),
                    })?;
                }
            }
            214 | 229 | 244 => {
                // Blade-local points (0, -100, -500) and (0, -1500, -500) at
                // model point 0x12 convert to Bevy (x, -y, -z) * 0.01 like the blade.
                effect.start(EffectOperation::QuadTrail(QuadTrailRecipe::new(
                    vec![
                        EffectAnchor::model_local(
                            0,
                            PointSelection::Index(18),
                            Vec3::new(0.0, 1.0, 5.0),
                        ),
                        EffectAnchor::model_local(
                            0,
                            PointSelection::Index(18),
                            Vec3::new(0.0, 15.0, 5.0),
                        ),
                    ],
                    RIBBON_SAMPLES,
                    RIBBON_FRAMES,
                    Arc::new(BladeRibbon),
                )))?;
            }
            223 | 238 | 253 => effect.start(EffectOperation::LeaseActors {
                kind: ActorLeaseKind::Hide,
                lease: ActorLease {
                    selection: StageSelection::Recipients,
                    coincident: StageCoincident::Exclude,
                    ticks: 6,
                },
            })?,
            _ => {}
        }
        if age == 260 + split {
            effect.start(EffectOperation::Mesh(live_blade(age, 15, split)))?;
        }
        if age == 260 + split {
            effect.start(EffectOperation::Mesh(ride_shadow()))?;
        }
        // Each slash saves nine blade snapshots over nine ticks.
        for slash in [214, 229, 244] {
            if let Some(index) = age.checked_sub(slash).filter(|index| *index < 9) {
                effect
                    .birth(index)
                    .start(EffectOperation::Mesh(blade_snapshot(index)))?;
            }
        }
        // Three smoke puffs per tick leave random descent points over ages 169..=183.
        if (169..184).contains(&age) {
            for _ in 0..3 {
                let point = SMOKE_POINTS
                    .get(context.random.random_range(0..SMOKE_POINTS.len()))
                    .copied()
                    .unwrap_or(SMOKE_POINTS[0]);
                context
                    .branch(None, 0)
                    .start(EffectOperation::ParticleBurst(ParticleRecipe {
                        sprite: SpriteRecipe {
                            assets: SpriteChoice::Fixed(SpriteAssetId(SMOKE)),
                            palettes: SpriteChoice::Fixed(SMOKE_PALETTE),
                            anchor: EffectAnchor::model(0, PointSelection::Index(point))
                                .unshifted(),
                            scale: SpriteScale::q12_masked(0x1000, 0xfff),
                            ..SpriteRecipe::DEFAULT
                        },
                        distribution: ParticleDistribution::Independent {
                            // Native jitter -200..199 per axis converts to Bevy -1.99..2.
                            position: VectorSpread::BoxRange {
                                min: Vec3::splat(-1.99),
                                max: Vec3::splat(2.0),
                            },
                            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
                        },
                        ..ParticleRecipe::DEFAULT
                    }))?;
            }
        }
        // The sky and moon draw for 160 ticks, sky ages 0..=159.
        if age < 170 {
            if let Some(sky) = age.checked_sub(10) {
                // Native (0, 0, -5000) moves to (0, -4900, -7692) at sky age 135.
                let position = if sky < 135 {
                    Vec3::new(0.0, 0.0, 50.0)
                } else {
                    Vec3::new(0.0, 49.0, 76.92)
                };
                // Raw RGB ((age << 12) / 10 << 7) >> 12 rises to 128, the neutral
                // modulation, over ten ticks; the moon draws at 128 from its first draw.
                let shade = (sky as f32 / 10.0).min(1.0);
                let color = Vec4::new(shade, shade, shade, 1.0);
                // The retained camera-plane offset starts at 0x400 and drops by 0x10 per tick.
                let scroll = (0x400 as f32 - 16.0 * sky as f32) * BATTLE_SCALE;
                // The position jumps at sky age 135, so the sprites take new keys there.
                let keys = if sky < 135 { 0 } else { 4 };
                for (index, shift) in [0.0, -40.96, 40.96].into_iter().enumerate() {
                    context.branch(None, sky * 4 + index as u32).start(
                        EffectOperation::ParticleBurst(backdrop(
                            keys + index as u16,
                            SKY,
                            EffectAnchor::frame(0, position),
                            Vec2::new(scroll + shift, 0.0),
                            Vec2::splat(2.0),
                            color,
                        )),
                    )?;
                }
                context
                    .branch(None, sky * 4 + 3)
                    .start(EffectOperation::ParticleBurst(backdrop(
                        keys + 3,
                        MOON,
                        EffectAnchor::frame(0, position),
                        Vec2::ZERO,
                        Vec2::splat(2.0),
                        Vec4::ONE,
                    )))?;
            }
        }
        if let Some(mist) = age.checked_sub(85).filter(|mist| *mist < 60) {
            // Black through mist age 35, then raw RGB rises to 64 over ten ticks.
            let shade = ((mist as f32 - 35.0) / 10.0).clamp(0.0, 1.0) * color::modulation(64);
            // The scrolling offset advances by 8 per tick and wraps by 2040 above -1025.
            let mut scroll = -3072.0 + 8.0 * mist as f32;
            while scroll > -1025.0 {
                scroll -= 2040.0;
            }
            // The scroll stays below -1025 through mist age 59, so the copies keep their keys.
            for copy in 0..3 {
                let x = (scroll + 2048.0 * copy as f32) * BATTLE_SCALE;
                context
                    .branch(None, mist * 3 + copy)
                    .start(EffectOperation::ParticleBurst(backdrop(
                        8 + copy as u16,
                        MIST,
                        EffectAnchor::frame(0, Vec3::new(0.0, 0.7, 9.04)),
                        Vec2::new(x, 0.0),
                        // The mist matrix halves the sprite's height.
                        Vec2::new(1.0, 0.5),
                        Vec4::new(shade, shade, shade, 1.0),
                    )))?;
            }
        }
        for recipient in 0..context.recipients {
            let start = 259 + 15 * recipient as u32;
            // Only recipients that the attack hits split; the others show their result at once.
            let splits = context
                .outcomes
                .get(recipient)
                .is_some_and(|outcome| outcome.hit);
            let target = EffectAnchor::recipient(PointSelection::Attachment(0));
            if age == start {
                let extent = context
                    .recipient_points
                    .get(recipient)
                    .cloned()
                    .flatten()
                    .context("the recipient camera requires the recipient's size")?
                    .extent;
                // Native turn X `(rand & 0x3ff) - 0x200`, Y `0x400` and Z `-(rand & 0x7ff)`
                // carries native `(size * 20, 0, 0)`. A Bevy extent is the native size * 0.01,
                // and native X keeps its sign in Bevy axes.
                let turn = euler_yxz(IVec3::new(
                    context.random.random_range(0..0x400) - 0x200,
                    0x400,
                    -context.random.random_range(0..0x800),
                ));
                let eye = turn * Vec3::new(extent * 20.0, 0.0, 0.0);
                let mut branch = context.branch(Some(recipient), 0);
                if splits {
                    // Sound 0x1a3 plays on channel 1.
                    branch.start(EffectOperation::sound(SoundRecipe::center(419)))?;
                } else {
                    branch.start(EffectOperation::RevealRecipient)?;
                }
                branch.start(EffectOperation::WordCamera(target_camera(eye)?))?;
            }
            if !splits {
                continue;
            }
            let mut branch = context.branch(Some(recipient), 0);
            if age == start + 3 {
                branch.start(EffectOperation::CaptureImage(CaptureRecipe {
                    slot: CaptureSlot(0),
                    view: CaptureView::Viewport {
                        anchor: target.clone(),
                    },
                    subject: CaptureSubject::Actor(target.clone()),
                    key: false,
                    size: UVec2::splat(128),
                    // The image renders until the invocation's visuals drain after age 275 + D.
                    ticks: (275 + split + 20 - age).min(4096) as u16,
                }))?;
                branch.start(EffectOperation::ScreenOverlay(OverlayRamp::Rise {
                    updates: NonZeroU8::MIN,
                }))?;
                branch.start(EffectOperation::RevealRecipient)?;
            }
            if age == start + 4 {
                // The split recipient stops drawing once its image is captured; it
                // has no disappearance of its own.
                branch.start(EffectOperation::ActorVisibility(ActorVisibility::Vanish {
                    fade: ActorVisibilityFade {
                        selection: StageSelection::Recipient,
                        coincident: StageCoincident::Exclude,
                        ticks: 1,
                    },
                    lease: None,
                }))?;
                if let Some(updates) = NonZeroU8::new(3) {
                    branch.start(EffectOperation::ScreenOverlay(OverlayRamp::Reverse {
                        updates,
                    }))?;
                }
                for (mesh, sign) in [(UPPER, 1.0), (LOWER, -1.0)] {
                    branch.start(EffectOperation::Mesh(split_half(mesh, sign)))?;
                }
            }
        }
        let mut effect = context.branch(None, 0);
        if age == 259 + split {
            effect.start(EffectOperation::WordCamera(CLOSING_CAMERA.load()?))?;
        }
        if age == 260 + split {
            for sound in [586, 587, 588] {
                effect.start(EffectOperation::Sound {
                    voice: SoundVoice::Group,
                    recipe: SoundRecipe::center(sound),
                })?;
            }
        }
        Ok(Flow::until(age >= 275 + split))
    }
}

impl OdinSword {
    /// Builds Odin's model, born hidden at age 83 so that his points publish at 84.
    ///
    /// Ages 84..=143 show him as a black silhouette at an eighth of his size
    /// above the rock, at native frame-local `(0, -900, -2000)` (Bevy
    /// `(0, 9, 20)`). From age 144 he rides at full size and color along
    /// [`rider`]. His stream starts at birth, so its slash motions meet the
    /// slashes at 214, 229 and 244.
    fn model(&self, split: u32) -> ModelRecipe {
        let rotation = Quat::from_xyzw(0.0, 1.0, 0.0, 0.0);
        let ticks = MODEL_BIRTH_TO_RIDE + 131 + split;
        let poses = (0..ticks)
            .map(|age| match (age + MODEL_BIRTH).checked_sub(143) {
                Some(ride) if ride > 0 => Transform {
                    translation: rider(ride, split),
                    rotation,
                    scale: Vec3::ONE,
                },
                _ => Transform {
                    translation: Vec3::new(0.0, 9.0, 20.0),
                    rotation,
                    scale: Vec3::splat(0.125),
                },
            })
            .collect::<Vec<_>>();
        // The silhouette is full black; the last sample restores the colors and holds.
        let shades = (0..=MODEL_BIRTH_TO_RIDE)
            .map(|age| ModelShade {
                tint: if age < MODEL_BIRTH_TO_RIDE {
                    Vec4::new(0.0, 0.0, 0.0, 1.0)
                } else {
                    Vec4::ZERO
                },
                additive: false,
            })
            .collect::<Vec<_>>();
        ModelRecipe {
            asset: ModelAssetId(0),
            slot: ModelSlot(0),
            ticks: ticks.min(4096) as u16,
            anchor: EffectAnchor::frame(0, Vec3::ZERO),
            poses: Cow::Owned(poses),
            shades: Cow::Owned(shades),
            // Fade `(relative - 8) * 0x1000 / 7` ends the ride over its last seven ticks.
            vanish: 7,
            // The presentation flags hide the model over the split phase, ages 259..259 + D.
            // Without recipients the phase is empty.
            hidden: Cow::Owned(
                iter::once(ModelHide {
                    ages: 0..1,
                    groups: ModelGroups::All,
                })
                .chain((split > 0).then(|| {
                    let start = (259 - MODEL_BIRTH) as u16;
                    ModelHide {
                        ages: start..(start as u32 + split).min(4096) as u16,
                        groups: ModelGroups::All,
                    }
                }))
                .collect(),
            ),
            ..ModelRecipe::DEFAULT
        }
    }
}

/// Selects the blade at model point 0x12, whose joint frame converts native
/// local `(x, y, z)` to Bevy `(x, -y, -z) * 0.01`.
const BLADE_POINT: EffectAnchor = EffectAnchor::model(0, PointSelection::Index(18));

/// Returns the blade phase counter drawn at age `age`.
///
/// The counter advances after each draw on ages 144..=222, 229..=237,
/// 244..=252 and 259 + D..=273 + D, where D is `split`.
fn blade_phase(age: u32, split: u32) -> u32 {
    [
        (144, 223),
        (229, 238),
        (244, 253),
        (259 + split, 274 + split),
    ]
    .into_iter()
    .map(|(start, end): (u32, u32)| age.clamp(start, end) - start)
    .sum()
}

/// Returns the live blade's black mix weight at age `age`.
///
/// The Q12 fade is `0x400 + ((sin((phase % 5) * 0x1000 / 5) << 10) >> 12)`
/// with a truncated Q12 sine, so the blade pulses between full and half brightness.
fn blade_fade(age: u32, split: u32) -> f32 {
    let angle = (blade_phase(age, split) % 5 * 0x1000 / 5) as f32;
    let sine = Q12::from_f32_trunc((angle * Angle::RADIANS_PER_UNIT).sin()).0;
    Q12(0x400 + Q12(0x400).mul(sine)).to_f32()
}

/// Builds the live blade clip that follows model point 0x12 over `ticks` ticks from age `start`.
fn live_blade(start: u32, ticks: u32, split: u32) -> MeshRecipe {
    let samples = (start..start + ticks)
        .map(|age| MeshSample {
            display_mix: Vec4::new(0.0, 0.0, 0.0, blade_fade(age, split)),
            ..MeshSample::IDENTITY
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: MeshAssetId(BLADE),
        anchor: BLADE_POINT,
        animation: MeshAnimation::Samples(samples.into()),
        motion: Some(MeshMotion::Point(PointTracking::Live)),
        ..MeshRecipe::DEFAULT
    }
}

/// Builds the blade snapshot born at emitter update `index`, in `0..9`.
///
/// The snapshot keeps the point frame of its birth and mixes toward black by
/// `age / 9`; it draws while `age < 9` and `age + index < 15`.
fn blade_snapshot(index: u32) -> MeshRecipe {
    let samples = (0..9u32.min(15 - index))
        .map(|age| MeshSample {
            display_mix: Vec4::new(0.0, 0.0, 0.0, age as f32 / 9.0),
            ..MeshSample::IDENTITY
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: MeshAssetId(BLADE),
        anchor: BLADE_POINT,
        animation: MeshAnimation::Samples(samples.into()),
        motion: Some(MeshMotion::Point(PointTracking::Birth)),
        ..MeshRecipe::DEFAULT
    }
}

/// Builds the ground shadow below the ride-off on relative ages 1..=14.
///
/// The shadow sits at frame-local native `(0, 0, z - 1000)`, where Odin's
/// native Z is `500 * (relative + 1)`, and its native Z axis has Q12 scale
/// `0x2000`. It draws black with vertex alpha `0x60` and an opaque center.
fn ride_shadow() -> MeshRecipe {
    let samples = (1..15u32)
        .map(|relative| {
            let z = 500.0 * (relative + 1) as f32 - 1000.0;
            MeshSample {
                // Native Z converts to Bevy -Z at scale 0.01.
                transform: Transform::from_xyz(0.0, 0.0, -z * BATTLE_SCALE)
                    .with_scale(Vec3::new(1.0, 1.0, 2.0)),
                ..MeshSample::IDENTITY
            }
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: MeshAssetId(SHADOW),
        anchor: FRAME,
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Builds an image half that slides apart from the recipient's projected center.
///
/// `sign` moves the upper half right and the lower half left. The speed starts
/// at 8 logical pixels per tick and decays as the integer `speed * 0xff0 >> 12`
/// after each tick, so the shifts are 8, 15, 21, 26, 30, 33, 35 and 36. The
/// halves keep the full capture color and disappear after the eighth tick.
fn split_half(mesh: usize, sign: f32) -> MeshRecipe {
    let mut shift = 0;
    let mut speed = 8;
    let frames = (0..8u16)
        .map(|tick| {
            shift += speed;
            speed = Q12(speed).mul(0xff0);
            MeshKeyframe {
                tick,
                sample: MeshSample {
                    transform: Transform::from_xyz(sign * shift as f32, sign * 32.0, 0.0),
                    ..MeshSample::IDENTITY
                },
            }
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: MeshAssetId(mesh),
        texture: MeshTexture::Capture(CaptureSlot(0)),
        motion: Some(MeshMotion::Screen(ScreenOrigin::Capture(CaptureSlot(0)))),
        animation: MeshAnimation::Keyframes {
            ticks: 8,
            frames: Cow::Owned(frames),
        },
        ..MeshRecipe::DEFAULT
    }
}

/// Counts the battle frames that sample the blade edge for a slash ribbon.
const RIBBON_SAMPLES: u16 = 9;

/// Counts the battle frames a slash ribbon draws; every segment retires at phase tick 15.
const RIBBON_FRAMES: u16 = 15;

/// Lists the blade ribbon color, packed `0x00ff8000`: R 0, G `0x80` and B `0xff`.
const RIBBON_COLOR: [f32; 3] = [0.0, 128.0, 255.0];

/// Gives the widened edge length, native 1400 units in Bevy units.
const RIBBON_EDGE: f32 = 14.0;

/// Draws a slash's blade ribbon from the sampled blade edges.
///
/// The first sample stores an edge pair. Each later sample `e` in `1..9` stores
/// four pairs interpolated at `k / 4` between the last stored pair and the new
/// sample, each widened so that its edge spans 1400 native units from a shifted
/// low end. Segment `(e, k)` joins the pair before it to its own pair. On phase
/// tick `t`, its age is `a = 4 - k + 4 (t - e)` and its combined age
/// `c = 4e + 3 + 4 (t - e)`. While `c < 36` the older pair mixes toward black by
/// `(a + 1) / 36` and the newer pair by `a / 36`; afterwards both hold the weights
/// of age `36 - (4e + k - 1)`. Every segment retires at combined age 60, phase tick 15.
#[derive(Debug)]
struct BladeRibbon;

impl QuadTrailBuilder for BladeRibbon {
    fn build(&self, frame: &QuadTrailFrame, quads: &mut Vec<TrailQuad>) -> Result<bool> {
        let tick = i32::from(frame.age);
        if tick >= i32::from(RIBBON_FRAMES) {
            return Ok(false);
        }
        let edge = |sample: &Vec<TrailPoint>| -> Option<(Vec3, Vec3)> {
            Some((sample.first()?.position, sample.get(1)?.position))
        };
        let Some(mut stored) = frame.samples.first().and_then(edge) else {
            return Ok(true);
        };
        let vertex = |position: Vec3, weight: f32| {
            let shade = (1.0 - weight).clamp(0.0, 1.0);
            TrailVertex {
                position,
                color: Vec4::new(
                    RIBBON_COLOR[0] * shade / 255.0,
                    RIBBON_COLOR[1] * shade / 255.0,
                    RIBBON_COLOR[2] * shade / 255.0,
                    1.0,
                ),
                texel: Vec2::ZERO,
            }
        };
        for (sample, e) in frame.samples.iter().skip(1).zip(1..) {
            let Some((low, high)) = edge(sample) else {
                break;
            };
            let base = stored;
            for k in 1..=4 {
                let fraction = k as f32 / 4.0;
                let low = base.0.lerp(low, fraction);
                let high = base.1.lerp(high, fraction);
                // The low end moves so that the edge spans exactly 1400 native units.
                let direction = (high - low).normalize_or_zero();
                let widened_low = 2.0 * low + direction * RIBBON_EDGE - high;
                let pair = (widened_low, widened_low + direction * RIBBON_EDGE);
                let previous = stored;
                stored = pair;
                if tick < e {
                    continue;
                }
                let combined = 4 * e + 3 + 4 * (tick - e);
                let age = if combined < 36 {
                    4 - k + 4 * (tick - e)
                } else {
                    36 - (4 * e + k - 1)
                };
                let older = (age + 1) as f32 / 36.0;
                let newer = age as f32 / 36.0;
                quads.push(TrailQuad([
                    vertex(previous.0, older),
                    vertex(previous.1, older),
                    vertex(pair.0, newer),
                    vertex(pair.1, newer),
                ]));
            }
        }
        Ok(true)
    }
}
