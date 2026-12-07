//! Defines Bahamut's sky, descent, charge, Mega Flare beam and explosions.
//!
//! [`Bahamut`] darkens the arena, opens a turning sky above frame 0 and lowers
//! the summon model through it. The model charges a light at its mouth and
//! fires a beam onto the recipients' side, which ends in explosions, smoke and
//! a shake. Runtime controllers own the model, meshes, sprites, camera and
//! arena fade.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Captures frame 0; picks a camera variant, which ends at 359; fades the arena to black over 5. |
//! | 9 | Hides the stage through 144. |
//! | 10 | Sounds; starts the sky through 154 and flash sprites through 50. |
//! | 84 | Shows the model 275 units above frame 0; it descends to 40 by 144, rises to 70 by 209 and is removed after 313. |
//! | 85 | Starts the appearance winds through 139. |
//! | 94 | The camera narrows to focal length 256; it returns to 512 at 209. |
//! | 145 | Sounds. |
//! | 155 | Lifts the arena fade to half black over 55. |
//! | 250 | Births four converging charge lines per tick through 279, each drawn for ten ticks. |
//! | 255 | Sounds; starts the charge light at the mouth through 289. |
//! | 285 | Starts the beam through 319, with a ring every five ticks through 310. |
//! | 315 | Sounds; starts the beam-end circle, explosion sprites through 329, five explosion bursts through 323 and the shake through 359. |
//! | 330 | Reveals result recipients. |
//! | 360 | Fades the arena back over 5 and returns. |
//!
//! # Differences
//!
//! Both differences are shared-state side effects between casts, which
//! Lifestream does not reproduce:
//!
//! - The beam basis is valid from its first tick. The original keeps the beam
//!   basis in executable data that it builds after the first composition, so
//!   the first cast after start draws the beam tube collapsed and the flare at
//!   the beam origin on that tick.
//! - The outer wind shell turns from its initial orientation on every cast. The
//!   original keeps the accumulated rotation for later casts.

mod data;

use super::Summon;
use crate::native::world_vec;
use lifestream_battle::authoring::{color, BATTLE_RATE};
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{
        EffectAsset, MeshMorph, MeshSource, ModelSource, SpriteFrames, SpriteSource, SpriteTextures,
    },
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorRadial, ArenaFadeRecipe, ArenaTarget, CameraCommand, CameraLift, CameraMotion,
        CameraProgramSource, CameraRecipe, ContinuityKey, EffectAnchor, EffectOperation,
        FrameRecipe, LinePath, LineRecipe, LineSegment, LineVertex, MeshAnimation, MeshAssetId,
        MeshMotion, MeshRecipe, MeshSample, ModelAssetId, ModelRecipe, ModelSlot, MotionFacing,
        MotionPath, MotionPhase, ParticleDistribution, ParticleRecipe, PointSelection, SoundRecipe,
        SoundVoice, SpriteAssetId, SpriteChoice, SpriteColor, SpritePlayback, SpriteRecipe,
        SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::Result;
use bevy::prelude::*;
use rand::{rngs::SmallRng, RngExt};
use std::{borrow::Cow, f32::consts::FRAC_PI_2, sync::Arc};

/// Declares Bahamut's action entry, framed between the invocation and the source actor.
pub(crate) static BAHAMUT: EffectScript = EffectScript {
    name: "bahamut",
    assets: Bahamut::ASSETS,
    entries: &EffectScriptEntry::start(&START),
};

/// Holds the entry behavior before its first tick.
static START: Summon<Bahamut> = Summon::new(Bahamut {
    variant: None,
    bombs: Vec::new(),
});

/// Plays Bahamut's sky, descent, charge, beam and explosions.
///
/// Frame 0 projects the invocation onto the world Z axis, moves 100 units toward
/// source actor 0 and faces along the signed world Z direction toward it. Every
/// placement uses that frame.
#[derive(Clone)]
pub(crate) struct Bahamut {
    /// Invocation-owned camera variant drawn at age 0; absent before the draw.
    pub variant: Option<CameraVariant>,
    /// Invocation-owned explosion sprites drawn from age 315, in birth order.
    pub bombs: Vec<Bomb>,
}

/// Selects one of the two camera programs drawn at random.
#[derive(Clone, Copy)]
pub(crate) enum CameraVariant {
    /// Plays the program that random bit `0x100` selects; it closes behind the targets.
    First,
    /// Plays the other program; it closes beside the targets.
    Second,
}

/// Holds an explosion sprite's placement while it plays the sixteen bomb banks.
#[derive(Clone)]
pub(crate) struct Bomb {
    /// Behavior-owned birth age in battle frames.
    pub birth: u32,
    /// Behavior-owned position in frame-local Bevy units.
    pub position: Vec3,
    /// Behavior-owned dimensionless sprite scale.
    pub scale: f32,
}

/// Identifies the sky mesh.
const SKY: MeshAssetId = MeshAssetId(0);

/// Identifies the appearance wind that follows the model.
const WIND_1: MeshAssetId = MeshAssetId(1);

/// Identifies the turning outer wind shell.
const WIND_2: MeshAssetId = MeshAssetId(2);

/// Identifies the charge and impact circle.
const CIRCLE: MeshAssetId = MeshAssetId(3);

/// Identifies the beam-tip flare.
const BRESS_1: MeshAssetId = MeshAssetId(4);

/// Identifies the beam tube.
const BRESS_2: MeshAssetId = MeshAssetId(5);

/// Identifies the beam ring.
const RING: MeshAssetId = MeshAssetId(6);

/// Identifies the explosion shell.
const EXP: MeshAssetId = MeshAssetId(7);

/// Identifies the flash sprite bank.
const FLASH: usize = 0;

/// Identifies the first of the sixteen bomb sprite banks.
const BOMB: usize = 1;

/// Declares a summon-directory mesh at descriptor multiplier `0xc8`.
///
/// Its textures resolve from the battle directory.
const fn mesh(asset: MeshAssetId, descriptor: &'static str) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale: 200.0,
        texture_directory: Some("ff7/data/battle"),
        ..MeshSource::new(asset.0, descriptor, MeshBlend::Fixed(EffectBlend::Additive))
    })
}

/// Declares a bomb bank from its table and texture.
const fn bomb(index: usize, table: &'static str, texture: &'static str) -> EffectAsset {
    EffectAsset::Sprite(SpriteSource::new(
        BOMB + index,
        table,
        SpriteTextures::Single(texture),
        SpriteFrames::Range { start: 0, end: 1 },
        EffectBlend::Additive,
    ))
}

impl Bahamut {
    /// Declares the summon model, the effect meshes, the flash bank and the bomb banks.
    pub(crate) const ASSETS: &'static [EffectAsset] = &[
        EffectAsset::Model(ModelSource {
            asset: ModelAssetId(0),
            prefix: "ff7/data/battle/bahamdat",
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 200.0,
            morph: Some(MeshMorph::Positions(&data::SKY_TARGET)),
            texture_directory: Some("ff7/data/battle"),
            ..MeshSource::new(
                SKY.0,
                "ff7/data/battle/summon/vahamut/sky_a.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        mesh(WIND_1, "ff7/data/battle/summon/vahamut/wind_1.rsd"),
        mesh(WIND_2, "ff7/data/battle/summon/vahamut/wind_2.rsd"),
        mesh(CIRCLE, "ff7/data/battle/summon/vahamut/circle_1.rsd"),
        mesh(BRESS_1, "ff7/data/battle/summon/vahamut/bress_1.rsd"),
        mesh(BRESS_2, "ff7/data/battle/summon/vahamut/bress_2.rsd"),
        mesh(RING, "ff7/data/battle/summon/vahamut/ring_1.rsd"),
        mesh(EXP, "ff7/data/battle/summon/vahamut/exp_1.rsd"),
        EffectAsset::Sprite(SpriteSource::new(
            FLASH,
            "ff7/data/battle/flash_1.s",
            SpriteTextures::Single("ff7/data/battle/flash_1.tex"),
            SpriteFrames::Range { start: 0, end: 1 },
            EffectBlend::Additive,
        )),
        bomb(
            0,
            "ff7/data/battle/bomb_1.s",
            "ff7/data/battle/summon/vahamut/bomb_1.tex",
        ),
        bomb(1, "ff7/data/battle/bomb_2.s", "ff7/data/battle/bomb_2.tex"),
        bomb(2, "ff7/data/battle/bomb_3.s", "ff7/data/battle/bomb_3.tex"),
        bomb(3, "ff7/data/battle/bomb_4.s", "ff7/data/battle/bomb_4.tex"),
        bomb(4, "ff7/data/battle/bomb_5.s", "ff7/data/battle/bomb_5.tex"),
        bomb(5, "ff7/data/battle/bomb_6.s", "ff7/data/battle/bomb_6.tex"),
        bomb(6, "ff7/data/battle/bomb_7.s", "ff7/data/battle/bomb_7.tex"),
        bomb(7, "ff7/data/battle/bomb_8.s", "ff7/data/battle/bomb_8.tex"),
        bomb(8, "ff7/data/battle/bomb_9.s", "ff7/data/battle/bomb_9.tex"),
        bomb(
            9,
            "ff7/data/battle/bomb_10.s",
            "ff7/data/battle/bomb_10.tex",
        ),
        bomb(
            10,
            "ff7/data/battle/bomb_11.s",
            "ff7/data/battle/bomb_11.tex",
        ),
        bomb(
            11,
            "ff7/data/battle/bomb_12.s",
            "ff7/data/battle/bomb_12.tex",
        ),
        bomb(
            12,
            "ff7/data/battle/bomb_13.s",
            "ff7/data/battle/bomb_13.tex",
        ),
        bomb(
            13,
            "ff7/data/battle/bomb_14.s",
            "ff7/data/battle/bomb_14.tex",
        ),
        bomb(
            14,
            "ff7/data/battle/bomb_15.s",
            "ff7/data/battle/bomb_15.tex",
        ),
        bomb(
            15,
            "ff7/data/battle/bomb_16.s",
            "ff7/data/battle/bomb_16.tex",
        ),
    ];
}

/// Defines frame 0's origin.
const FRAME: EffectAnchor = EffectAnchor::frame(0, Vec3::ZERO);

/// Defines the charge light's center at the model's mouth.
///
/// Native `(0, -8750, 1700)` converts to Bevy local `(0, 87.5, -17)`.
const CHARGE: Vec3 = Vec3::new(0.0, 87.5, -17.0);

/// Returns the four charge lines born on a tick of ages 250..=279.
///
/// Each line has a native X angle `0..0x1000`, Y angle `-0x400` and Z angle
/// `-0x400..0x400`, composed as `Ry * Rx * Rz`, and lies along its native local
/// X axis from the charge center. Its start distance `d0` is `1000..1500` and it
/// moves inward by `v = trunc(-d0 / 10)` before each of its ten draws. On draw
/// `a` the inner end lies at `D = d0 + (a + 1) * v`, raw `(255, 255, 0)`, and the
/// outer end at `D + ((0x1000 - s) * 500 >> 12)`, raw `(128, 128, 0)`, where
/// `s` is the Q12 sine of `trunc(trunc(a * 0x1000 / 10) / 4)` angle units.
fn charge_lines(random: &mut SmallRng) -> LineRecipe {
    let segments: Vec<_> = (0..4)
        .map(|_| {
            let x = random.random_range(0..0x1000);
            let z = random.random_range(0..0x800) - 0x400;
            let start = 1000 + random.random_range(0..500);
            let step = -start / 10;
            // Native local +X keeps its sign in Bevy axes.
            let axis = euler_yxz(IVec3::new(x, -0x400, z)) * Vec3::X * BATTLE_SCALE;
            let frames: Arc<[[LineVertex; 2]]> = (0..10)
                .map(|draw: i32| {
                    let inner = start + (draw + 1) * step;
                    let angle = Q12::ratio(draw, 10).0 / 4;
                    let sine = Trig::F32Trunc.sin(Angle(angle)).0;
                    let outer = inner + Q12(sine).complement().mul(500);
                    [
                        LineVertex {
                            position: CHARGE + axis * inner as f32,
                            color: Vec3::new(1.0, 1.0, 0.0),
                        },
                        LineVertex {
                            position: CHARGE + axis * outer as f32,
                            color: color::flat_rgb(IVec3::new(128, 128, 0)),
                        },
                    ]
                })
                .collect();
            LineSegment {
                delay: 0,
                path: LinePath::Samples(frames),
            }
        })
        .collect();
    LineRecipe::new(FRAME, segments.into())
}

/// Defines the beam origin.
///
/// Native `(0, -8300, 2000)` converts to Bevy local `(0, 83, -20)`.
const BEAM_ORIGIN: Vec3 = Vec3::new(0.0, 83.0, -20.0);

/// Defines the beam's pitch about the frame X axis.
///
/// Native angle `0x630` in Q12 turns. A rotation about X keeps its angle when
/// native axes become Bevy `(x, -y, -z)`.
const BEAM_PITCH: f32 = 0x630 as f32 * Angle::RADIANS_PER_UNIT;

/// Defines the beam's full length in Bevy units; native 15000 converts to 150.
const BEAM_LENGTH: f32 = 150.0;

/// Lists the flash sprite gray levels, one per tick.
///
/// Raw grays are 0, 32, 64, 96, 128, 96, 64 and 32.
const FLASH_GRAYS: [Vec4; 8] = [
    Vec4::new(0.0, 0.0, 0.0, 1.0),
    Vec4::new(
        color::modulation(32),
        color::modulation(32),
        color::modulation(32),
        1.0,
    ),
    Vec4::new(
        color::modulation(64),
        color::modulation(64),
        color::modulation(64),
        1.0,
    ),
    Vec4::new(
        color::modulation(96),
        color::modulation(96),
        color::modulation(96),
        1.0,
    ),
    Vec4::new(1.0, 1.0, 1.0, 1.0),
    Vec4::new(
        color::modulation(96),
        color::modulation(96),
        color::modulation(96),
        1.0,
    ),
    Vec4::new(
        color::modulation(64),
        color::modulation(64),
        color::modulation(64),
        1.0,
    ),
    Vec4::new(
        color::modulation(32),
        color::modulation(32),
        color::modulation(32),
        1.0,
    ),
];

/// Defines the first camera program in frame-local Bevy axes, lasting 359 ticks.
///
/// Native `(x, y, z)` becomes Bevy `(x, -y, -z)` at scale 0.01. The focal
/// length is 256 over ticks 94..208 and returns to 512 at 209.
const FIRST_CAMERA: CameraProgramSource = CameraProgramSource {
    anchor: FRAME,
    follow: false,
    ticks: 359,
    commands: &[
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-50.0, 10.0, 0.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 10.0, 0.0))),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 9,
            target: Vec3::new(-50.0, 20.0, 0.0),
        }),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 9,
            target: Vec3::new(0.0, 50.0, 0.0),
        }),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-70.0, 160.0, 0.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 195.0, 0.0))),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 75,
            target: Vec3::new(-90.0, 140.0, 0.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(75)),
        CameraCommand::focus(CameraMotion::Hold(10)),
        CameraCommand::eye(CameraMotion::Hold(10)),
        CameraCommand::Focal(256),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 200.0, 3.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(0.0, 50.0, 2.0))),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 45,
            target: Vec3::new(0.0, 50.0, 4.0),
        }),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 45,
            target: Vec3::new(0.0, 0.0, 1.0),
        }),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 15,
            target: Vec3::new(0.0, 45.0, 0.0),
        }),
        CameraCommand::eye(CameraMotion::Distance {
            ticks: 15,
            target: Vec3::new(0.0, 60.0, -50.0),
        }),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 55,
            target: Vec3::new(0.0, 88.0, 0.0),
        }),
        CameraCommand::eye(CameraMotion::Distance {
            ticks: 55,
            target: Vec3::new(0.0, 90.0, -20.0),
        }),
        CameraCommand::Focal(512),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(20.0, 150.0, 20.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 25.0, -50.0))),
        CameraCommand::eye(CameraMotion::Distance {
            ticks: 35,
            target: Vec3::new(-30.0, 85.0, -20.0),
        }),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 35,
            target: Vec3::new(0.0, 90.0, -15.0),
        }),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-30.0, 85.0, -20.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 90.0, -15.0))),
        CameraCommand::eye(CameraMotion::Hold(50)),
        CameraCommand::focus(CameraMotion::Hold(50)),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 10,
            target: Vec3::new(-100.0, 40.0, -100.0),
        }),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 10,
            target: Vec3::new(0.0, 35.0, -60.0),
        }),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(0.0, -10.0, -140.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 18.0, -100.0))),
        CameraCommand::eye(CameraMotion::Hold(10)),
        CameraCommand::focus(CameraMotion::Hold(10)),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-10.0, 20.0, 10.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 0.0, -100.0))),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 15,
            target: Vec3::new(-110.0, 100.0, 50.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(15)),
        CameraCommand::eye(CameraMotion::Hold(30)),
        CameraCommand::focus(CameraMotion::Hold(30)),
        CameraCommand::End,
    ],
};

/// Defines the second camera program in frame-local Bevy axes, lasting 359 ticks.
///
/// Native `(x, y, z)` becomes Bevy `(x, -y, -z)` at scale 0.01. The focal
/// length is 256 over ticks 94..208 and returns to 512 at 209.
const SECOND_CAMERA: CameraProgramSource = CameraProgramSource {
    anchor: FRAME,
    follow: false,
    ticks: 359,
    commands: &[
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-50.0, 10.0, 0.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 10.0, 0.0))),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 9,
            target: Vec3::new(-50.0, 20.0, 0.0),
        }),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 9,
            target: Vec3::new(0.0, 50.0, 0.0),
        }),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(90.0, 150.0, 0.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 195.0, 0.0))),
        CameraCommand::eye(CameraMotion::Hold(75)),
        CameraCommand::focus(CameraMotion::Hold(75)),
        CameraCommand::focus(CameraMotion::Hold(10)),
        CameraCommand::eye(CameraMotion::Hold(10)),
        CameraCommand::Focal(256),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 200.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(0.0, 80.0, -50.0))),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 50,
            target: Vec3::new(0.0, 40.0, -10.0),
        }),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 50,
            target: Vec3::new(-40.0, 40.0, -50.0),
        }),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 10,
            target: Vec3::new(0.0, 40.0, -10.0),
        }),
        CameraCommand::eye(CameraMotion::Distance {
            ticks: 10,
            target: Vec3::new(-30.0, 35.0, -40.0),
        }),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 55,
            target: Vec3::new(0.0, 88.0, -10.0),
        }),
        CameraCommand::eye(CameraMotion::Distance {
            ticks: 55,
            target: Vec3::new(-20.0, 90.0, -23.0),
        }),
        CameraCommand::Focal(512),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-40.0, 60.0, -150.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 75.0, -50.0))),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 35,
            target: Vec3::new(40.0, 60.0, -150.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(35)),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(15.0, 85.0, -15.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 85.0, -15.0))),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 50,
            target: Vec3::new(30.0, 80.0, -50.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(50)),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 10,
            target: Vec3::new(40.0, 40.0, -100.0),
        }),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 10,
            target: Vec3::new(0.0, 35.0, -60.0),
        }),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(40.0, 40.0, -100.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 35.0, -60.0))),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 10,
            target: Vec3::new(45.0, 20.0, 10.0),
        }),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 10,
            target: Vec3::new(0.0, 0.0, -100.0),
        }),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(45.0, 20.0, 10.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 0.0, -100.0))),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 15,
            target: Vec3::new(50.0, 60.0, 60.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(15)),
        CameraCommand::eye(CameraMotion::Hold(30)),
        CameraCommand::focus(CameraMotion::Hold(30)),
        CameraCommand::End,
    ],
};

impl EffectBehavior for Bahamut {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            self.variant = Some(if context.random.random_bool(0.5) {
                CameraVariant::First
            } else {
                CameraVariant::Second
            });
        }
        // Explosion sprites sample their placement before the branch borrows the context.
        if (315..330).contains(&age) {
            for _ in 0..2 {
                // Native X -4000..3999, Y -4000..-1 and Z 5000..14999 convert to
                // Bevy local X -40..40, Y 0..40 and Z -50..-150.
                let x = context.random.random_range(-4000..4000) as f32;
                let y = context.random.random_range(-4000..0) as f32;
                let z = context.random.random_range(5000..15000) as f32;
                // Native Q12 scale 0x3000..0x67ff converts to 3..6.5.
                let scale = Q12(context.random.random_range(0x3000..0x6800)).to_f32();
                self.bombs.push(Bomb {
                    birth: age,
                    position: world_vec(Vec3::new(x, y, z)),
                    scale,
                });
            }
        }
        // Explosion bursts at 315..323 sample placement and growth rates.
        let burst = if (315..=323).contains(&age) && age % 2 == 1 {
            // Native X -3000..2999, Y -5000..-1 and Z 7000..12999 convert by (x, -y, -z) * 0.01.
            let x = context.random.random_range(-3000..3000) as f32;
            let y = context.random.random_range(-5000..0) as f32;
            let z = context.random.random_range(7000..13000) as f32;
            let shell = Q12(context.random.random_range(256..384)).to_f32();
            let wind = Q12(context.random.random_range(0x400..0x600)).to_f32();
            Some((world_vec(Vec3::new(x, y, z)), shell, wind))
        } else {
            None
        };
        let first = matches!(self.variant, Some(CameraVariant::First));
        let lines = (250..280)
            .contains(&age)
            .then(|| charge_lines(&mut context.random));
        let mut effect = context.branch(None, 0);
        if let Some(lines) = lines {
            effect.start(EffectOperation::Lines(lines))?;
        }
        match age {
            0 => {
                effect.start(EffectOperation::CaptureFrame(FrameRecipe::along_z(
                    0,
                    EffectAnchor::INVOCATION,
                    EffectAnchor::source(PointSelection::Index(0)),
                    // Native center offset 10000 converts to 100 world units.
                    100.0,
                )))?;
                let camera = if first { FIRST_CAMERA } else { SECOND_CAMERA };
                effect.start(EffectOperation::WordCamera(camera.load()?))?;
                effect.start(EffectOperation::ArenaFade {
                    recipe: ArenaFadeRecipe {
                        samples: Cow::Owned(arena()),
                        color: Vec3::ZERO,
                    },
                    target: ArenaTarget::Mix,
                })?;
            }
            // Stage flags hide the stage over ages 9..144.
            9 => effect.start(EffectOperation::hidden_stage(136))?,
            10 => {
                for sound in [636, 637, 638] {
                    effect.start(EffectOperation::Sound {
                        voice: SoundVoice::Group,
                        recipe: SoundRecipe::center(sound),
                    })?;
                }
                // The two sky copies turn in opposite directions.
                effect.start(EffectOperation::Mesh(sky(Vec3::new(0.0, 201.0, 0.0), 1.0)))?;
                effect.start(EffectOperation::Mesh(sky(Vec3::new(0.0, 200.0, 0.0), -1.0)))?;
            }
            84 => effect.start(EffectOperation::Model(model()))?,
            85 => {
                effect.start(EffectOperation::Mesh(rising_wind()))?;
                effect.start(EffectOperation::Mesh(outer_wind()))?;
            }
            145 => {
                for sound in [639, 640, 641] {
                    effect.start(EffectOperation::Sound {
                        voice: SoundVoice::Group,
                        recipe: SoundRecipe::center(sound),
                    })?;
                }
            }
            255 => {
                effect.start(EffectOperation::Mesh(charge()))?;
                for sound in [642, 643, 644] {
                    effect.start(EffectOperation::Sound {
                        voice: SoundVoice::Group,
                        recipe: SoundRecipe::center(sound),
                    })?;
                }
            }
            285 => effect.start(EffectOperation::Mesh(beam()))?,
            315 => {
                for sound in [645, 646, 647] {
                    effect.start(EffectOperation::Sound {
                        voice: SoundVoice::Group,
                        recipe: SoundRecipe::center(sound),
                    })?;
                }
                // The beam end lies 15000 native units along the beam's negative native Z.
                let end = BEAM_ORIGIN + Quat::from_rotation_x(BEAM_PITCH) * Vec3::Z * BEAM_LENGTH;
                effect.start(EffectOperation::Mesh(circle(end, 2.0)))?;
                // The scene moves by native Y -100 on even frames and +100 on odd ones;
                // the camera moves the other way, which is Bevy Y -1 on the first frame.
                // The amplitude holds for 15 frames and falls over the next 30.
                effect.start(EffectOperation::Camera(CameraRecipe::lift(
                    (0..45u16).map(|age| {
                        let amplitude = if age < 15 {
                            1.0
                        } else {
                            1.0 - f32::from(age - 15) / 30.0
                        };
                        let sign = if age % 2 == 0 { -1.0 } else { 1.0 };
                        amplitude * sign
                    }),
                    CameraLift::View,
                )))?;
            }
            _ => {}
        }
        // Two flashes per tick appear 200 units above frame 0.
        if (10..51).contains(&age) {
            effect
                .birth(age - 10)
                .start(EffectOperation::ParticleBurst(ParticleRecipe {
                    sprite: SpriteRecipe {
                        assets: SpriteChoice::Fixed(SpriteAssetId(FLASH)),
                        playback: SpritePlayback::Hold {
                            frame: SpriteChoice::Fixed(0),
                            ticks: 8,
                        },
                        color: SpriteColor::Steps(&FLASH_GRAYS),
                        // Native Y -20000 converts to Bevy local Y 200.
                        anchor: EffectAnchor::frame(0, Vec3::new(0.0, 200.0, 0.0)),
                        // Native Q12 scale 0x1000..0x1fff converts to 1..2.
                        scale: SpriteScale::UniformRange {
                            min: Q12(0x1000).to_f32(),
                            max: Q12(0x1fff).to_f32(),
                        },
                        ..SpriteRecipe::DEFAULT
                    },
                    count: 2,
                    distribution: ParticleDistribution::Independent {
                        // Native X/Z -1000..999 converts to -10..9.99.
                        position: VectorSpread::BoxRange {
                            min: Vec3::new(-10.0, 0.0, -10.0),
                            max: Vec3::new(9.99, 0.0, 9.99),
                        },
                        velocity: VectorSpread::Fixed { value: Vec3::ZERO },
                    },
                    ..ParticleRecipe::DEFAULT
                }))?;
        }
        // Six rings start along the growing beam, five ticks apart.
        if let Some(ring_age) = age.checked_sub(285).filter(|ring_age| *ring_age < 30) {
            if ring_age % 5 == 0 {
                effect.start(EffectOperation::Mesh(ring(beam_length(ring_age))))?;
            }
        }
        // The beam-tip flare moves with the beam front.
        if let Some(beam_age) = age.checked_sub(285).filter(|beam_age| *beam_age < 35) {
            effect.start(EffectOperation::Mesh(flare(beam_age)))?;
        }
        if let Some((position, shell, wind)) = burst {
            effect.start(EffectOperation::Mesh(explosion(position, shell)))?;
            effect.start(EffectOperation::Mesh(impact_wind(position, wind)))?;
            effect.start(EffectOperation::Mesh(circle(position, 1.0)))?;
        }
        // Each explosion sprite shows bomb bank n on its nth tick.
        for (index, bomb) in self.bombs.iter().enumerate() {
            let Some(frame) = age.checked_sub(bomb.birth).filter(|frame| *frame < 16) else {
                continue;
            };
            effect
                .birth(index as u32 * 16 + frame)
                .start(EffectOperation::Sprite(SpriteRecipe {
                    assets: SpriteChoice::Fixed(SpriteAssetId(BOMB + frame as usize)),
                    playback: SpritePlayback::Hold {
                        frame: SpriteChoice::Fixed(0),
                        ticks: 1,
                    },
                    // Native ray offset -256 converts to 2.56 units toward the camera.
                    anchor: EffectAnchor {
                        radial: AnchorRadial::Fixed { distance: -2.56 },
                        ..EffectAnchor::frame(0, bomb.position)
                    },
                    scale: SpriteScale::uniform(bomb.scale),
                    ..SpriteRecipe::DEFAULT
                }))?;
        }
        if age == 330 {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age >= 360))
    }
}

/// Applies the progress easing of Bahamut's model path to `progress` in `0..=1`.
///
/// A negative `parameter` eases the complement. The high byte of its magnitude
/// counts quarter-sine passes; the low byte plus one weighs the eased value
/// against `progress` out of 256.
pub(super) fn ease(progress: f32, parameter: i16) -> f32 {
    let magnitude = i32::from(parameter).abs();
    let weight = ((magnitude & 0xff) + 1) as f32 / 256.0;
    let complement = parameter < 0;
    let mut shaped = if complement { 1.0 - progress } else { progress };
    for _ in 0..(magnitude >> 8) {
        shaped = (shaped * FRAC_PI_2).sin();
    }
    if complement {
        shaped = 1.0 - shaped;
    }
    shaped * weight + progress * (1.0 - weight)
}

/// Returns the model height above frame 0 in Bevy units at an effect age.
///
/// Native Y eases from -27500 to -4000 over ages 84..143 with parameter
/// `0x0280`, then to -7000 over ages 144..208 with `0xfe01`, and holds there.
/// Native -Y is Bevy +Y at scale 0.01.
fn height(age: u32) -> f32 {
    let native = match age {
        0..144 => -27500.0 + ease(age.saturating_sub(84) as f32 / 60.0, 0x0280) * 23500.0,
        144..209 => -4000.0 + ease((age - 144) as f32 / 65.0, -0x1ff) * -3000.0,
        _ => -7000.0,
    };
    -native * BATTLE_SCALE
}

/// Returns the beam length in Bevy units at a beam age before the closing phase.
///
/// Native length grows as `(age * 0x1000 / 30) * 15000 >> 12`.
fn beam_length(age: u32) -> f32 {
    BEAM_LENGTH * (age as f32 / 30.0)
}

/// Builds the arena darkening curve from age 0 through 364.
///
/// The arena fades to black over five ticks, lifts to half black over ages
/// 155..209 and clears over ages 360..364. Half black is stage fade `0x800`.
fn arena() -> Vec<f32> {
    let half = color::stage_weight(0x800);
    (0..365u32)
        .map(|age| match age {
            0..5 => (age + 1) as f32 / 5.0,
            5..155 => 1.0,
            155..210 => 1.0 - (1.0 - half) * (age - 154) as f32 / 55.0,
            210..360 => half,
            _ => half * (1.0 - (age - 359) as f32 / 5.0),
        })
        .collect()
}

/// Builds a sky copy at `center` that turns in the direction of `sign`.
///
/// The sky is hidden for ten ticks, fades in through 34, deforms over ticks
/// 35..64 to weight 0.75 and fades out over ticks 85..144. Native yaw `age * 0x10`
/// is in Q12 turns, and native Q12 scale `0x2000` converts to 2.
fn sky(center: Vec3, sign: f32) -> MeshRecipe {
    let samples = (0..145u32)
        .map(|age| {
            let opacity = match age {
                0..10 => 0.0,
                10..35 => (age - 9) as f32 / 25.0,
                35..85 => 1.0,
                _ => 1.0 - (age - 84) as f32 / 60.0,
            };
            MeshSample {
                transform: Transform {
                    translation: center,
                    rotation: Quat::from_rotation_y(
                        sign * (age * 0x10) as f32 * Angle::RADIANS_PER_UNIT,
                    ),
                    scale: Vec3::splat(2.0),
                },
                // The deformation follows each draw, so a draw shows the previous tick's weight.
                shape: (age.saturating_sub(35).min(30)) as f32 / 40.0,
                opacity,
                ..MeshSample::IDENTITY
            }
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: SKY,
        anchor: FRAME,
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Builds the model's descent, rise and hold, removed after age 313.
///
/// Native auxiliary scale `0x0c00` converts to 0.75. Native facing `+0x800`
/// turns the model half a revolution. Path velocities use world axes; the
/// path moves along world Y only, so the frame heading does not apply.
fn model() -> ModelRecipe {
    let phases = (84..313u32)
        .map(|age| MotionPhase {
            ticks: 1,
            travel: 0.0,
            // A one-tick phase at 30 ticks per second moves by `velocity / 30`.
            velocity: Vec3::new(0.0, (height(age + 1) - height(age)) * BATTLE_RATE, 0.0),
            acceleration: Vec3::ZERO,
        })
        .collect::<Vec<_>>();
    let start = EffectAnchor::frame(0, Vec3::new(0.0, height(84), 0.0));
    ModelRecipe {
        asset: ModelAssetId(0),
        slot: ModelSlot(0),
        ticks: 230,
        anchor: start.clone(),
        transform: Transform {
            rotation: Quat::from_xyzw(0.0, 1.0, 0.0, 0.0),
            scale: Vec3::splat(0.75),
            ..Transform::IDENTITY
        },
        motion: Some(MotionPath {
            target: start,
            offset: Vec3::ZERO,
            facing: MotionFacing::Fixed,
            phases: Cow::Owned(phases),
        }),
        ..ModelRecipe::DEFAULT
    }
}

/// Builds the wind that stretches from the model's root down to the stage during the descent.
///
/// The wind sits 20 units below the model root (native `+2000` Y). Its X and Z
/// scale is Q12 `0x1c00` = 1.75 and its Y scale is `(model_y + 27500) / 2000`
/// in native units, capped at `0x7fff / 0x1000`. It turns `age << 7` Q12 turns
/// and fades out over 55 ticks.
fn rising_wind() -> MeshRecipe {
    let samples = (0..55u32)
        .map(|age| {
            let root = height(85 + age);
            // Native `model_y + 27500` equals Bevy `275 - root` in hundredths.
            let stretch = ((275.0 - root) / 20.0).min(Q12(32767).to_f32());
            MeshSample {
                transform: Transform {
                    translation: Vec3::new(0.0, root - 20.0, 0.0),
                    rotation: Quat::from_rotation_y((age << 7) as f32 * Angle::RADIANS_PER_UNIT),
                    scale: Vec3::new(Q12(0x1c00).to_f32(), stretch, Q12(0x1c00).to_f32()),
                },
                opacity: 1.0 - age as f32 / 55.0,
                ..MeshSample::IDENTITY
            }
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: WIND_1,
        anchor: FRAME,
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Builds the outer wind shell around the descending model.
///
/// The shell sits at the rising wind's position, 20 units below the model
/// root, and keeps Q12 scale `0x1c00` = 1.75 on every axis. It turns `-160` Q12
/// turns per tick, fades out over 55 ticks and flickers on odd ticks by a
/// further sixteenth of its remaining opacity.
fn outer_wind() -> MeshRecipe {
    let samples = (0..55u32)
        .map(|age| {
            let opacity = 1.0 - age as f32 / 55.0;
            MeshSample {
                transform: Transform {
                    translation: Vec3::new(0.0, height(85 + age) - 20.0, 0.0),
                    rotation: Quat::from_rotation_y(-160.0 * age as f32 * Angle::RADIANS_PER_UNIT),
                    scale: Vec3::splat(Q12(0x1c00).to_f32()),
                },
                opacity: if age % 2 == 1 {
                    opacity * 15.0 / 16.0
                } else {
                    opacity
                },
                ..MeshSample::IDENTITY
            }
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: WIND_2,
        anchor: FRAME,
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Builds the camera-facing charge light at the model's mouth.
///
/// The light's native Q12 scale is `age * 0x180 / 25` over ages 0..=24 and
/// holds `0x180` over 25..=29. Over 30..=34 it grows by `n * 0xe80 / 5` while
/// it fades out by `n * 0x1000 / 5`, where `n = age - 30`.
fn charge() -> MeshRecipe {
    let samples = (0..35)
        .map(|age: i32| {
            let (scale, fade) = match age {
                0..25 => (age * 0x180 / 25, 0),
                25..30 => (0x180, 0),
                _ => (0x180 + (age - 30) * 0xe80 / 5, Q12::ratio(age - 30, 5).0),
            };
            MeshSample {
                transform: Transform::from_scale(Vec3::splat(Q12(scale).to_f32())),
                opacity: 1.0 - Q12(fade).to_f32(),
                ..MeshSample::IDENTITY
            }
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: CIRCLE,
        anchor: EffectAnchor::frame(0, CHARGE),
        animation: MeshAnimation::Samples(samples.into()),
        motion: Some(MeshMotion::Camera),
        ..MeshRecipe::DEFAULT
    }
}

/// Builds the beam tube that grows for 30 ticks and collapses into its end over five.
///
/// The tube sits at the beam front and stretches back along the beam with
/// native Z scale `min(length * 0x1000 / 1800, 0x7fff)` and X/Y scale `0x700`.
/// It rolls `0x80` Q12 turns per tick. Native roll about Z becomes a negative
/// roll about Bevy Z because native Y and Z flip.
fn beam() -> MeshRecipe {
    let pitch = Quat::from_rotation_x(BEAM_PITCH);
    let samples = (0..35u32)
        .map(|age| {
            let (front, length, opacity) = if age < 30 {
                let length = beam_length(age);
                (length, length, 1.0)
            } else {
                let progress = (age - 30) as f32 / 5.0;
                (BEAM_LENGTH, BEAM_LENGTH * (1.0 - progress), 1.0 - progress)
            };
            // Native length 1800 converts to 18 Bevy units.
            let stretch = (length / 18.0).min(Q12(32767).to_f32());
            MeshSample {
                transform: Transform {
                    translation: BEAM_ORIGIN + pitch * Vec3::Z * front,
                    rotation: pitch
                        * Quat::from_rotation_z(-((age * 0x80) as f32) * Angle::RADIANS_PER_UNIT),
                    scale: Vec3::new(0.4375, 0.4375, stretch),
                },
                opacity,
                ..MeshSample::IDENTITY
            }
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: BRESS_2,
        anchor: FRAME,
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Builds the camera-facing flare drawn for a tick at the beam front.
///
/// Consecutive flares continue each other, so the flare moves smoothly with the front.
///
/// The flare sits at native beam-local Z `1000 - length`. It draws at its
/// descriptor size: the native Q12 scale `0x50` applies to a transform whose
/// rotation the flare does not use. It fades with the beam during the closing phase.
fn flare(age: u32) -> MeshRecipe {
    let (front, opacity) = if age < 30 {
        (beam_length(age), 1.0)
    } else {
        (BEAM_LENGTH, 1.0 - (age - 30) as f32 / 5.0)
    };
    // Native beam-local Z `1000 - length` lies `length - 1000` along the beam.
    let point = BEAM_ORIGIN + Quat::from_rotation_x(BEAM_PITCH) * Vec3::Z * (front - 10.0);
    MeshRecipe {
        mesh: BRESS_1,
        anchor: EffectAnchor::frame(0, point),
        animation: MeshAnimation::Samples(
            vec![MeshSample {
                opacity,
                ..MeshSample::IDENTITY
            }]
            .into(),
        ),
        motion: Some(MeshMotion::Camera),
        // The flare is one object that moves with the beam front.
        continuity: Some(ContinuityKey(0)),
        ..MeshRecipe::DEFAULT
    }
}

/// Builds a beam ring at `length` along the beam that grows for ten ticks.
///
/// Scale `ease(0x03ff) * 0x1200 >> 12` reaches 1.125. The ring is visible for
/// five ticks and fades out over five.
fn ring(length: f32) -> MeshRecipe {
    let pitch = Quat::from_rotation_x(BEAM_PITCH);
    let samples = (0..10u32)
        .map(|age| MeshSample {
            transform: Transform {
                translation: BEAM_ORIGIN + pitch * Vec3::Z * length,
                rotation: pitch,
                scale: Vec3::splat(1.125 * ease((age + 1) as f32 / 10.0, 0x03ff)),
            },
            opacity: 1.0 - age.saturating_sub(4) as f32 / 5.0,
            ..MeshSample::IDENTITY
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: RING,
        anchor: FRAME,
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Builds a camera-facing circle at `point` with dimensionless spawn scale `spawn`.
///
/// The circle's native Q12 scale is `0x200 + age * 0x1600 / 4` over ages
/// 0..=3 and `0x1800` over 4..=7, while it fades out by `(age - 4) * 0x1000 / 4`.
fn circle(point: Vec3, spawn: f32) -> MeshRecipe {
    let samples = (0..8)
        .map(|age: i32| {
            let (scale, fade) = if age < 4 {
                (0x200 + age * 0x1600 / 4, 0)
            } else {
                (0x1800, Q12::ratio(age - 4, 4).0)
            };
            MeshSample {
                transform: Transform::from_scale(Vec3::splat(Q12(scale).to_f32() * spawn)),
                opacity: 1.0 - Q12(fade).to_f32(),
                ..MeshSample::IDENTITY
            }
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: CIRCLE,
        anchor: EffectAnchor::frame(0, point),
        animation: MeshAnimation::Samples(samples.into()),
        motion: Some(MeshMotion::Camera),
        ..MeshRecipe::DEFAULT
    }
}

/// Builds an explosion shell at `point` whose scale starts at and grows by `rate`.
///
/// The growth rate damps by `0xf00 / 0x1000` per tick and the shell turns
/// `0x40` Q12 turns per tick. It glows orange `(255, 128, 0)` while fading in
/// over 15 ticks, then mixes to black while fading out over 10.
fn explosion(point: Vec3, rate: f32) -> MeshRecipe {
    let mut scale = rate;
    let mut velocity = rate;
    let samples = (0..25u32)
        .map(|age| {
            let sample = MeshSample {
                transform: Transform {
                    translation: point,
                    rotation: Quat::from_rotation_y((age * 0x40) as f32 * Angle::RADIANS_PER_UNIT),
                    scale: Vec3::splat(scale),
                },
                display_mix: if age < 15 {
                    Vec4::new(1.0, 128.0 / 255.0, 0.0, 1.0)
                } else {
                    Vec4::new(0.0, 0.0, 0.0, 1.0)
                },
                opacity: if age < 15 {
                    (age + 1) as f32 / 15.0
                } else {
                    1.0 - (age - 14) as f32 / 10.0
                },
                ..MeshSample::IDENTITY
            };
            scale += velocity;
            velocity *= 0.9375;
            sample
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: EXP,
        anchor: FRAME,
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Builds an explosion wind at `point` whose scale starts at and grows by `rate`.
///
/// The growth rate damps by `0xf00 / 0x1000` per tick. The wind is visible
/// for ten ticks and fades out over five.
fn impact_wind(point: Vec3, rate: f32) -> MeshRecipe {
    let mut scale = rate;
    let mut velocity = rate;
    let samples = (0..15u32)
        .map(|age| {
            let sample = MeshSample {
                transform: Transform {
                    translation: point,
                    scale: Vec3::splat(scale),
                    ..Transform::IDENTITY
                },
                opacity: 1.0 - age.saturating_sub(9) as f32 / 5.0,
                ..MeshSample::IDENTITY
            };
            scale += velocity;
            velocity *= 0.9375;
            sample
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: WIND_2,
        anchor: FRAME,
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}
