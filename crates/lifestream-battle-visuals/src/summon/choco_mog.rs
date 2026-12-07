//! Defines Choco/Mog's running chocobo, dust clouds, flash and dancing eyes.
//!
//! [`ChocoMog`] runs the summon model from behind the party toward frame 0,
//! trails dust behind it, flashes a pulsing screen image, then turns the model
//! sideways while stars circle above it. Runtime controllers own the model,
//! sprites and the screen quad.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Captures frame 0; picks a camera variant. |
//! | 5 | Shows the model 150 units behind frame 0; sounds; dust trails it through 64. |
//! | 24 | The camera follows model point 0 through 43. |
//! | 44 | The camera returns to frame axes; it ends at 149. |
//! | 64 | The model reaches 2.5 units behind frame 0. |
//! | 65 | Starts the screen flash through 84, rising dust through 114 and sounds. |
//! | 84 | The model moves 50 units behind frame 0 and turns a quarter. |
//! | 85 | Circles four stars through 119; draws eye sprites at model point 13 through 134 and hides the model's eye groups. |
//! | 133 | Hides the model and holds its pose; the eyes stay at its last model point 13. |
//! | 135 | Reveals result recipients; the model is removed. |
//! | 150 | Returns. |

use super::{heading, Summon};
use lifestream_battle::authoring::{BATTLE_RATE, BATTLE_SCALE};
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::asset::{palette_row, EffectBlend};

use lifestream_battle::authoring::{
    asset::{
        EffectAsset, ModelSource, QuadSource, SpriteFrames, SpriteSource, SpriteTableSource,
        SpriteTextures, TextureSource,
    },
    behavior::{births, EffectBehavior, EffectContext, Flow},
    recipe::{
        CameraAttachment, CameraCommand, CameraMotion, CameraProgramSource, ContinuityKey,
        EffectAnchor, EffectOperation, FrameRecipe, MeshAnimation, MeshAssetId, MeshMotion,
        MeshRecipe, MeshSample, MeshTexture, ModelAssetId, ModelGroups, ModelHide, ModelRecipe,
        ModelSlot, ModelTurn, MotionFacing, MotionPath, MotionPhase, ParticleDistribution,
        ParticleIntegrator, ParticleRecipe, PointSelection, ScreenOrigin, SoundRecipe, SoundVoice,
        SpriteAssetId, SpriteChoice, SpritePlayback, SpriteRecipe, SpriteScale, TextureAssetId,
        VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    PointPose,
};
use lifestream_render::model::ModelDepth;

use anyhow::Result;
use bevy::prelude::*;
use lifestream_formats::battle::CameraLane;
use rand::RngExt;
use std::{borrow::Cow, f32::consts::TAU};

/// Declares Choco/Mog's action entry, framed between the invocation and the source actor.
pub(crate) static CHOCO_MOG: EffectScript = EffectScript {
    name: "choco-mog",
    assets: ChocoMog::ASSETS,
    entries: &EffectScriptEntry::start(&Summon::new(ChocoMog {
        variant: None,
        heading: 1.0,
    })),
};

/// Plays Choco/Mog's model run, dust, screen flash, stars and eye sprites.
///
/// Frame 0 projects the invocation onto the world Z axis and faces along the signed
/// world Z direction toward source actor 0. Every placement uses that frame.
#[derive(Clone, Copy)]
pub(crate) struct ChocoMog {
    /// Invocation-owned camera variant drawn at age 0; absent before the draw.
    pub variant: Option<CameraVariant>,
    /// Invocation-owned world Z sign of frame forward, sampled at age 0 through [`heading`].
    pub heading: f32,
}

/// Selects one of the two camera programs drawn at random.
#[derive(Clone, Copy)]
pub(crate) enum CameraVariant {
    /// Starts low, pulls the eye back beside the model, then views from above.
    Low,
    /// Starts higher, swings the eye wide beside the model, then views from behind.
    High,
}

impl ChocoMog {
    /// Declares the summon model, dust, star and eye banks and the flash quad.
    pub(crate) const ASSETS: &'static [EffectAsset] = &[
        EffectAsset::Model(ModelSource {
            asset: ModelAssetId(0),
            prefix: "ff7/data/battle/mogurida",
        }),
        // Each dust table draws its group with the next palette row, rows 0 through 15.
        EffectAsset::Sprite(SpriteSource::new(
            0,
            "ff7/data/battle/summon/choco/smoke_x1.s",
            SpriteTextures::Single("ff7/data/battle/chocob00.tex"),
            SpriteFrames::Appended(&[
                (
                    SpriteTableSource::File("ff7/data/battle/summon/choco/smoke_x2.s"),
                    1,
                ),
                (
                    SpriteTableSource::File("ff7/data/battle/summon/choco/smoke_x3.s"),
                    2,
                ),
                (
                    SpriteTableSource::File("ff7/data/battle/summon/choco/smoke_x4.s"),
                    3,
                ),
                (
                    SpriteTableSource::File("ff7/data/battle/summon/choco/smoke_x5.s"),
                    4,
                ),
                (
                    SpriteTableSource::File("ff7/data/battle/summon/choco/smoke_x6.s"),
                    5,
                ),
                (
                    SpriteTableSource::File("ff7/data/battle/summon/choco/smoke_x7.s"),
                    6,
                ),
                (
                    SpriteTableSource::File("ff7/data/battle/summon/choco/smoke_x8.s"),
                    7,
                ),
                (
                    SpriteTableSource::File("ff7/data/battle/summon/choco/smoke_x9.s"),
                    8,
                ),
                (
                    SpriteTableSource::File("ff7/data/battle/summon/choco/smoke_10.s"),
                    9,
                ),
                (
                    SpriteTableSource::File("ff7/data/battle/summon/choco/smoke_11.s"),
                    10,
                ),
                (
                    SpriteTableSource::File("ff7/data/battle/summon/choco/smoke_12.s"),
                    11,
                ),
                (
                    SpriteTableSource::File("ff7/data/battle/summon/choco/smoke_13.s"),
                    12,
                ),
                (
                    SpriteTableSource::File("ff7/data/battle/summon/choco/smoke_14.s"),
                    13,
                ),
                (
                    SpriteTableSource::File("ff7/data/battle/summon/choco/smoke_15.s"),
                    14,
                ),
                (
                    SpriteTableSource::File("ff7/data/battle/summon/choco/smoke_16.s"),
                    15,
                ),
            ]),
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource {
            palette: palette_row(0x7c08),
            ..SpriteSource::new(
                1,
                "ff7/data/battle/summon/choco/stars.s",
                SpriteTextures::Single("ff7/data/battle/chocob01.tex"),
                SpriteFrames::Range { start: 0, end: 1 },
                EffectBlend::Additive,
            )
        }),
        EffectAsset::Sprite(SpriteSource {
            palette: palette_row(0x7d48),
            // Descriptor flags 0x2a3c draw by source alpha in the scene pass:
            // the black pupils cover the face.
            ..SpriteSource::new(
                2,
                "ff7/data/battle/eye_1.s",
                SpriteTextures::Single("ff7/data/battle/chocob03.tex"),
                SpriteFrames::Range { start: 0, end: 8 },
                EffectBlend::Opaque,
            )
        }),
        EffectAsset::Texture(TextureSource {
            asset: TextureAssetId(0),
            texture: "ff7/data/battle/boom_a.tex",
            palette: 0,
        }),
        // Native extents 2040 x 1528 at view depth `projection * 8` cover 255 x 191 logical pixels.
        EffectAsset::Quad(QuadSource {
            asset: MeshAssetId(0),
            size: Vec2::new(255.0, 191.0),
            uv: Rect {
                min: Vec2::ZERO,
                max: Vec2::new(254.0 / 256.0, 190.0 / 256.0),
            },
            cells: UVec2::ONE,
            wave: None,
            // Descriptor flags 0x2a3c draw in the scene pass by source alpha: the
            // picture is opaque and its color-keyed
            // background is transparent.
            blend: EffectBlend::Opaque,
            depth: ModelDepth::Overlay,
        }),
    ];
}

/// Defines frame 0's origin.
const FRAME: EffectAnchor = EffectAnchor::frame(0, Vec3::ZERO);

/// Defines the model's start 150 units behind frame 0.
///
/// Native effect Z -15000 converts to Bevy local Z 150 at scale 0.01.
const START: Vec3 = Vec3::new(0.0, 0.0, 150.0);

/// Defines the model's run destination 2.5 units behind frame 0.
const RUN_END: Vec3 = Vec3::new(0.0, 0.0, 2.5);

/// Defines the model's placement after the quarter turn.
///
/// Native effect X -750 and Z -5000 convert to Bevy local (-7.5, 0, 50).
const SIDE: Vec3 = Vec3::new(-7.5, 0.0, 50.0);

/// Defines the circle center of the four stars.
///
/// Native (50, -500, -5000) converts to Bevy local (0.5, 5, 50).
const STAR_CENTER: Vec3 = Vec3::new(0.5, 5.0, 50.0);

/// Defines the opening camera of the low variant, looking at the model's start for 24 ticks.
const LOW_OPENING: CameraProgramSource = CameraProgramSource {
    anchor: FRAME,
    follow: false,
    ticks: 24,
    commands: &[
        CameraCommand::focus(CameraMotion::Set(START)),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(0.0, 5.0, -50.0))),
        CameraCommand::focus(CameraMotion::Hold(24)),
        CameraCommand::eye(CameraMotion::Hold(24)),
        CameraCommand::End,
    ],
};

/// Defines the opening camera of the high variant, looking at the model's start for 24 ticks.
const HIGH_OPENING: CameraProgramSource = CameraProgramSource {
    anchor: FRAME,
    follow: false,
    ticks: 24,
    commands: &[
        CameraCommand::focus(CameraMotion::Set(START)),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(0.0, 10.0, -50.0))),
        CameraCommand::focus(CameraMotion::Hold(24)),
        CameraCommand::eye(CameraMotion::Hold(24)),
        CameraCommand::End,
    ],
};

/// Selects model point 0, which both camera lanes follow over ages 24..43.
const MODEL_POINT: CameraAttachment = CameraAttachment {
    model: ModelSlot(0),
    point: PointPose::Joint(0),
};

/// Defines the low variant's camera that follows model point 0 for 20 ticks.
///
/// Lane offsets turn with frame 0. The second linear eye move replaces the
/// first before either lane advances, so the eye moves from (-5, 10, -10)
/// toward (-20, 15, -50).
const LOW_FOLLOW: CameraProgramSource = CameraProgramSource {
    anchor: FRAME,
    follow: false,
    ticks: 20,
    commands: &[
        CameraCommand::Attach {
            lane: CameraLane::Focus,
            target: MODEL_POINT,
        },
        CameraCommand::Attach {
            lane: CameraLane::Eye,
            target: MODEL_POINT,
        },
        CameraCommand::focus(CameraMotion::Set(Vec3::ZERO)),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-5.0, 10.0, -10.0))),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 20,
            target: Vec3::new(-8.0, 12.0, -30.0),
        }),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 20,
            target: Vec3::new(-20.0, 15.0, -50.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(20)),
        CameraCommand::End,
    ],
};

/// Defines the high variant's camera that follows model point 0 for 20 ticks.
///
/// Lane offsets turn with frame 0.
const HIGH_FOLLOW: CameraProgramSource = CameraProgramSource {
    anchor: FRAME,
    follow: false,
    ticks: 20,
    commands: &[
        CameraCommand::Attach {
            lane: CameraLane::Focus,
            target: MODEL_POINT,
        },
        CameraCommand::Attach {
            lane: CameraLane::Eye,
            target: MODEL_POINT,
        },
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 0.0, -10.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-8.0, 5.0, -10.0))),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 20,
            target: Vec3::new(-60.0, 5.0, -20.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(20)),
        CameraCommand::End,
    ],
};

/// Defines the low variant's closing camera in frame-local Bevy axes, lasting 105 ticks.
///
/// The eye and focus clocks overlap, so each view changes when its focus
/// command loads: at ticks 0, 40 and 90 of this program.
const LOW_CLOSING: CameraProgramSource = CameraProgramSource {
    anchor: FRAME,
    follow: false,
    ticks: 105,
    commands: &[
        CameraCommand::eye(CameraMotion::Hold(20)),
        CameraCommand::focus(CameraMotion::Set(Vec3::ZERO)),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-50.0, 50.0, 50.0))),
        CameraCommand::focus(CameraMotion::Hold(40)),
        CameraCommand::eye(CameraMotion::Hold(40)),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 2.0, 50.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(0.0, 3.0, 70.0))),
        CameraCommand::focus(CameraMotion::Hold(50)),
        CameraCommand::eye(CameraMotion::Hold(50)),
        CameraCommand::focus(CameraMotion::Set(Vec3::ZERO)),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-100.0, 50.0, 50.0))),
        CameraCommand::focus(CameraMotion::Hold(15)),
        CameraCommand::eye(CameraMotion::Hold(15)),
        CameraCommand::End,
    ],
};

/// Defines the high variant's closing camera in frame-local Bevy axes, lasting 105 ticks.
///
/// The eye and focus clocks overlap, so each view changes when its focus
/// command loads: at ticks 0, 40 and 90 of this program.
const HIGH_CLOSING: CameraProgramSource = CameraProgramSource {
    anchor: FRAME,
    follow: false,
    ticks: 105,
    commands: &[
        CameraCommand::eye(CameraMotion::Hold(20)),
        CameraCommand::focus(CameraMotion::Set(Vec3::ZERO)),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-20.0, 20.0, 70.0))),
        CameraCommand::focus(CameraMotion::Hold(40)),
        CameraCommand::eye(CameraMotion::Hold(40)),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 2.0, 50.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(0.0, 3.0, 70.0))),
        CameraCommand::focus(CameraMotion::Hold(50)),
        CameraCommand::eye(CameraMotion::Hold(50)),
        CameraCommand::focus(CameraMotion::Set(Vec3::ZERO)),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-100.0, 50.0, 50.0))),
        CameraCommand::focus(CameraMotion::Hold(15)),
        CameraCommand::eye(CameraMotion::Hold(15)),
        CameraCommand::End,
    ],
};

/// Defines a dust puff sprite that plays the 16 dust groups.
///
/// The native Q12 scale is `0x1000 + (random & mask)`.
const fn dust(anchor: EffectAnchor, mask: i32) -> SpriteRecipe {
    SpriteRecipe {
        anchor,
        scale: SpriteScale::q12_masked(0x1000, mask),
        ..SpriteRecipe::DEFAULT
    }
}

/// Defines a sprite drawn for one tick from `bank` at `anchor`.
const fn flash_sprite(
    bank: usize,
    frame: usize,
    palette: u8,
    anchor: EffectAnchor,
    scale: f32,
) -> ParticleRecipe {
    ParticleRecipe {
        sprite: SpriteRecipe {
            assets: SpriteChoice::Fixed(SpriteAssetId(bank)),
            palettes: SpriteChoice::Fixed(palette),
            playback: SpritePlayback::Hold {
                frame: SpriteChoice::Fixed(frame),
                ticks: 1,
            },
            anchor,
            scale: SpriteScale::uniform(scale),
            ..SpriteRecipe::DEFAULT
        },
        ..ParticleRecipe::DEFAULT
    }
}

/// Lists the flash quad's X/Y scale for each age residue modulo 7.
///
/// Native Q12 diagonals 4096, 5461, 6826, 8192, 7168, 6144 and 5120 divide by 0x1000.
const FLASH_SCALES: [f32; 7] = [
    1.0,
    Q12(5461).to_f32(),
    Q12(6826).to_f32(),
    2.0,
    1.75,
    1.5,
    1.25,
];

impl EffectBehavior for ChocoMog {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            self.variant = Some(if context.random.random_bool(0.5) {
                CameraVariant::Low
            } else {
                CameraVariant::High
            });
            self.heading = heading(context);
        }
        let low = matches!(self.variant, Some(CameraVariant::Low));
        // Native planar speed `r = 100..199` at angle `a = random & 0x7ff` in Q12
        // turns gives X `cos(a) * r` and Z `-sin(a) * r`; the rise is `20..49`.
        // Native per-update `(x, y, z)` converts to Bevy `(x, -y, -z) * 0.01 * 30`
        // per second.
        let puffs = if age.checked_sub(5).is_some_and(|run| run < 60) {
            (0..3)
                .map(|_| {
                    let radius = context.random.random_range(100..200) as f32;
                    let angle =
                        context.random.random_range(0..0x800) as f32 * Angle::RADIANS_PER_UNIT;
                    let rise = context.random.random_range(20..50) as f32;
                    Vec3::new(angle.cos() * radius, rise, angle.sin() * radius)
                        * BATTLE_SCALE
                        * BATTLE_RATE
                })
                .collect()
        } else {
            Vec::new()
        };
        let mut effect = context.branch(None, 0);
        match age {
            0 => {
                effect.start(EffectOperation::CaptureFrame(FrameRecipe::along_z(
                    0,
                    EffectAnchor::INVOCATION,
                    EffectAnchor::source(PointSelection::Index(0)),
                    0.0,
                )))?;
                let camera = if low { LOW_OPENING } else { HIGH_OPENING };
                effect.start(EffectOperation::WordCamera(camera.load()?))?;
            }
            5 => {
                for sound in [589, 590, 591] {
                    effect.start(EffectOperation::Sound {
                        voice: SoundVoice::Group,
                        recipe: SoundRecipe::center(sound),
                    })?;
                }
                effect.start(EffectOperation::Model(self.model()))?;
            }
            24 => {
                let camera = if low { LOW_FOLLOW } else { HIGH_FOLLOW };
                effect.start(EffectOperation::WordCamera(camera.load()?))?;
            }
            44 => {
                let camera = if low { LOW_CLOSING } else { HIGH_CLOSING };
                effect.start(EffectOperation::WordCamera(camera.load()?))?;
            }
            65 => {
                for sound in [592, 593, 594] {
                    effect.start(EffectOperation::Sound {
                        voice: SoundVoice::Group,
                        recipe: SoundRecipe::center(sound),
                    })?;
                }
                effect.start(EffectOperation::Mesh(MeshRecipe {
                    mesh: MeshAssetId(0),
                    texture: MeshTexture::Image(TextureAssetId(0)),
                    motion: Some(MeshMotion::Screen(ScreenOrigin::CENTER)),
                    animation: MeshAnimation::Samples(
                        (0..20)
                            .map(|age| MeshSample {
                                transform: Transform::from_scale(
                                    Vec2::splat(FLASH_SCALES[age % 7]).extend(1.0),
                                ),
                                ..MeshSample::IDENTITY
                            })
                            .collect::<Vec<_>>()
                            .into(),
                    ),
                    ..MeshRecipe::DEFAULT
                }))?;
            }
            _ => {}
        }
        // Three puffs per tick trail the running model behind its root.
        if let Some(run) = age.checked_sub(5).filter(|run| *run < 60) {
            // Native effect Z `-15000 + 250 * t` converts to Bevy local Z `150 - 2.5 * t`.
            let anchor = EffectAnchor::frame(0, Vec3::new(0.0, 0.0, 150.0 - 2.5 * run as f32));
            for (puff, velocity) in puffs.into_iter().enumerate() {
                effect
                    .birth(run * 3 + puff as u32)
                    .start(EffectOperation::ParticleBurst(ParticleRecipe {
                        // Native mask 0x7ff gives 0x1000 + 0x7ff = 1.49976 at most.
                        sprite: dust(anchor.clone(), 0x7ff),
                        count: 1,
                        distribution: ParticleDistribution::Independent {
                            position: VectorSpread::Fixed { value: Vec3::ZERO },
                            velocity: VectorSpread::Fixed { value: velocity },
                        },
                        // Native planar damping 0xe00 / 0x1000 follows each move.
                        velocity_scale: Vec3::new(Q12(0xe00).to_f32(), 1.0, Q12(0xe00).to_f32()),
                        integrator: ParticleIntegrator::PositionFirst,
                        ..ParticleRecipe::DEFAULT
                    }))?;
            }
        }
        // Three puffs per tick rise from the ground between frame 0 and the model.
        for birth in births(age, 65, 50, 1) {
            effect
                .birth(birth)
                .start(EffectOperation::ParticleBurst(ParticleRecipe {
                    // Native mask 0x1fff gives 0x1000 + 0x1fff = 2.99976 at most.
                    sprite: dust(FRAME, 0x1fff),
                    count: 3,
                    distribution: ParticleDistribution::Independent {
                        // Native X -2000..1999 and Z -3000..-1 convert to Bevy local X -20..20 and Z 0..30.
                        position: VectorSpread::BoxRange {
                            min: Vec3::new(-20.0, 0.0, 0.01),
                            max: Vec3::new(19.99, 0.0, 30.0),
                        },
                        // Native rise 20..49 per update converts by 0.01 * 30.
                        velocity: VectorSpread::BoxRange {
                            min: Vec3::new(0.0, 20.0 * BATTLE_SCALE * BATTLE_RATE, 0.0),
                            max: Vec3::new(0.0, 49.0 * BATTLE_SCALE * BATTLE_RATE, 0.0),
                        },
                    },
                    integrator: ParticleIntegrator::PositionFirst,
                    ..ParticleRecipe::DEFAULT
                }))?;
        }
        if let Some(orbit) = age.checked_sub(85).filter(|orbit| *orbit < 35) {
            for star in 0..4 {
                // Base angle 0x40 per update plus 0x400 per star, in Q12 turns.
                let angle = (orbit * 0x40 + star * 0x400) as f32 * Angle::RADIANS_PER_UNIT;
                // Native radius 150 converts to 1.5; native Z flips to Bevy local Z.
                let offset = Vec3::new(1.5 * angle.cos(), 0.0, -1.5 * angle.sin());
                effect
                    .birth(orbit * 4 + star)
                    .start(EffectOperation::ParticleBurst(ParticleRecipe {
                        // Each star continues its draw of the previous update.
                        continuity: Some(ContinuityKey(star as u16)),
                        // Native Q12 scale 0x500 converts to 0.3125.
                        ..flash_sprite(
                            1,
                            0,
                            16,
                            EffectAnchor::frame(0, STAR_CENTER + offset),
                            0.3125,
                        )
                    }))?;
            }
        }
        // The eyes draw for 50 updates; the last two use the hidden model's held point.
        if let Some(dance) = age.checked_sub(85).filter(|dance| *dance < 50) {
            // Native point-local offsets (-50, 120, -90) and (50, 120, -90)
            // convert to Bevy (x, -y, -z) * 0.01 in this point's frame; they
            // place the eyes on the face over the hidden eye groups.
            for (index, x) in [-0.5, 0.5].into_iter().enumerate() {
                let anchor = EffectAnchor::model_local(
                    0,
                    PointSelection::Index(13),
                    Vec3::new(x, -1.2, 0.9),
                );
                effect
                    .birth(dance * 2 + index as u32)
                    .start(EffectOperation::ParticleBurst(ParticleRecipe {
                        // Each eye continues its draw of the previous update.
                        continuity: Some(ContinuityKey(4 + index as u16)),
                        ..flash_sprite(
                            2,
                            (dance & 7) as usize,
                            21,
                            anchor,
                            // Native Q12 scale 0x200 converts to 0.125.
                            0.125,
                        )
                    }))?;
            }
        }
        if age == 135 {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age >= 150))
    }
}

impl ChocoMog {
    /// Builds the model run, the hold, the jump to the side placement, the quarter turn and the closing hide.
    ///
    /// The run covers native effect Z -15000 to -250 in 59 steps of 250. Path
    /// velocities use world axes, so the jump applies the sampled frame heading.
    /// The disappear event at age 133 hides the body; its pose holds through
    /// age 134 so the eye sprites keep the last model point 13.
    fn model(&self) -> ModelRecipe {
        let jump = SIDE - RUN_END;
        ModelRecipe {
            asset: ModelAssetId(0),
            slot: ModelSlot(0),
            ticks: 130,
            anchor: EffectAnchor::frame(0, START),
            transform: Transform::from_rotation(Quat::from_xyzw(0.0, 1.0, 0.0, 0.0)),
            motion: Some(MotionPath {
                target: EffectAnchor::frame(0, RUN_END),
                offset: Vec3::ZERO,
                facing: MotionFacing::Fixed,
                phases: Cow::Owned(vec![
                    MotionPhase {
                        ticks: 59,
                        travel: 1.0 / 59.0,
                        velocity: Vec3::ZERO,
                        acceleration: Vec3::ZERO,
                    },
                    MotionPhase {
                        ticks: 19,
                        travel: 0.0,
                        velocity: Vec3::ZERO,
                        acceleration: Vec3::ZERO,
                    },
                    // A frame turned half a revolution maps local X and Z to their negatives.
                    MotionPhase {
                        ticks: 1,
                        travel: 0.0,
                        velocity: Vec3::new(jump.x, 0.0, jump.z) * self.heading * BATTLE_RATE,
                        acceleration: Vec3::ZERO,
                    },
                    MotionPhase {
                        ticks: 49,
                        travel: 0.0,
                        velocity: Vec3::ZERO,
                        acceleration: Vec3::ZERO,
                    },
                ]),
            }),
            // Native facing +0x400 is a quarter turn about native Y, which is
            // a negative turn about Bevy Y.
            turn: Some(ModelTurn {
                tick: 79,
                rotation: Quat::from_rotation_y(-TAU / 4.0),
            }),
            // From age 85 the eye sprites replace the third and fourth textured
            // groups (`mogurida` part 12, groups 2 and 3); from age 133 the whole body hides.
            hidden: Cow::Borrowed(&[
                ModelHide {
                    ages: 80..128,
                    groups: ModelGroups::Textured(&[2, 3]),
                },
                ModelHide {
                    ages: 128..130,
                    groups: ModelGroups::All,
                },
            ]),
            frozen: Cow::Borrowed(&[128..130]),
            ..ModelRecipe::DEFAULT
        }
    }
}
