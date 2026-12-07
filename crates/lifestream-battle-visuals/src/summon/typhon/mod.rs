//! Defines Typhon's color-cycling arena, wind, upside-down view and falls into the sky.
//!
//! [`Typhon`] tints the arena with a cycling stage color, raises wind meshes
//! around frame 0 and shows the summon model with its eye flash. Curved smoke,
//! a bending wind tube and pieces of the arena image rise around the targets.
//! At age 284 a camera world turn shows the scene upside down while the model
//! counter-turns and stays upright. The sky mesh appears above the targets, a
//! white background replaces the stage sky, and arena pieces and the hit
//! recipients fall up into the sky, so on screen they drop. Runtime controllers
//! own the model, meshes, sprites, trails, polygons, screen layers, staged
//! recipients, camera tracks and arena leases.
//!
//! # Coordinate space
//!
//! Frame 0 sits 70 world units (native 7000) from the invocation position
//! toward the acting actor. Native `(x, y, z)` converts to frame-local Bevy
//! `(x, -y, -z)` at 0.01. Native X rotations keep their angle about Bevy X.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Captures frame 0; starts the camera program; tints the arena with the color cycle through 403. |
//! | 5 | Sounds; starts the `WIND_1` and `WIND_2` emitters through 89. |
//! | 74 | Shows the Typhon model through 307; it fades in additively from black over 14 ticks. |
//! | 75 | Starts the two-point eye flash. |
//! | 120 | Sounds. |
//! | 154 | Captures the arena image ([`fragment`]). |
//! | 155 | Starts the curved smoke through 194 ([`smoke`]). |
//! | 170 | Starts the wind tube through 354 ([`tube`]) and the short fragments through 219. |
//! | 280 | Sounds; raises the white overlay over 4 ticks and reverses it at 284 over 4. |
//! | 284 | Turns the world upside down through 404; the model counter-turns. |
//! | 285 | Shows the turning `SKY_1` mesh through 404. |
//! | 310 | Sounds; starts the late fragments through 359 and the black ring quads through 354; raises the white background over 20 ticks. |
//! | 320 | Hit recipients start to fall into the sky two ticks apart ([`fall`]); each presents its result at its second crossing. |
//! | 330 | Hides the stage sky through 403. |
//! | 380 | Raises the white overlay over 15 ticks; reverses it at 405 over 5. |
//! | 404 | Returns the recipients to their heights. |
//! | 405 | Presents the results of missed recipients; the arena image ends. |
//! | 405 + tail | Returns after the camera program; the tail is 15 ticks when a recipient is missed, otherwise zero. |
//!
//! The white background is a full-viewport additive screen layer behind the
//! stage that mixes black toward white by `age / 20`, the original's screen
//! depth 0.9999; it shows where nothing else draws. After it the original sets
//! stage flag 4, which hides the stage sky until age 404.
//!
//! # Differences from the original
//!
//! - Randomness (allowed): draws come from the invocation's random stream. The
//!   late fragments, their rings and bounces and the puff scales are drawn when
//!   the fragment or the fall starts instead of on each original update.
//! - Callback slots (allowed, not determinable): an impact puff is a private
//!   task that starts on its crossing tick here; the original runs it on that
//!   tick or the next, depending on which private slots are free.

mod data;
mod fall;
mod fragment;
mod smoke;
mod tube;

use super::Summon;
use crate::native::world_vec;
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, ModelSource},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        ArenaFadeRecipe, ArenaMeshes, ArenaTarget, CameraCommand, CameraMotion, CameraOffset,
        CameraProgramSource, CameraRecipe, ContinuityKey, EffectAnchor, EffectOperation,
        FrameRecipe, MeshAnimation, MeshAssetId, MeshRecipe, MeshSample, ModelAssetId, ModelRecipe,
        ModelShade, ModelSlot, OverlayRamp, ParticleRecipe, PointSelection, PolygonBlend,
        ScreenCorner, ScreenLayerRecipe, ScreenPlacement, ScreenQuad, SoundRecipe, SoundVoice,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::battle::CameraWordEasing;
use rand::RngExt;
use std::{
    borrow::Cow,
    f32::consts::{FRAC_PI_2, PI},
    num::NonZeroU8,
    sync::Arc,
};

/// Declares Typhon's action entry, framed between the invocation and the source actor.
pub(crate) static TYPHON: EffectScript = EffectScript {
    name: "typhon",
    assets: Typhon::ASSETS,
    entries: &EffectScriptEntry::start(&BEHAVIOR),
};

/// Declares the action entry's behavior, framed between the invocation and the source actor.
static BEHAVIOR: Summon<Typhon> = Summon::new(Typhon {
    forward: 1.0,
    tail: 15,
    queue: Vec::new(),
});

/// Plays Typhon's color-cycling arena, wind, upside-down view and falls into the sky.
///
/// Frame 0 projects the invocation onto the world Z axis, faces along the signed
/// world Z direction toward source actor 0 and moves 70 world units along that
/// heading. Every placement uses that frame.
#[derive(Clone)]
pub(crate) struct Typhon {
    /// Invocation-owned world Z sign of frame forward, sampled at age 0 from the position of source actor 0.
    pub forward: f32,
    /// Invocation-owned camera tail in ticks, selected at age 0: 15 when a recipient is missed, otherwise zero.
    pub tail: u16,
    /// Invocation-owned operations waiting for their invocation age, with their recipient branch.
    pub queue: Vec<(u32, Option<usize>, EffectOperation)>,
}

/// Identifies the eye flash.
const EYE_1: MeshAssetId = MeshAssetId(0);
/// Identifies the turning sky.
const SKY_1: MeshAssetId = MeshAssetId(1);
/// Identifies the rising wind streak.
const WIND_1: MeshAssetId = MeshAssetId(2);
/// Identifies the turning wind ring.
const WIND_2: MeshAssetId = MeshAssetId(3);

/// Declares a mesh at descriptor multiplier 200 (parameter `0xc8`) with textures in the battle directory.
const fn mesh(asset: MeshAssetId, descriptor: &'static str, cull: bool) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale: 200.0,
        texture_directory: Some("ff7/data/battle"),
        cull,
        ..MeshSource::new(asset.0, descriptor, MeshBlend::Fixed(EffectBlend::Additive))
    })
}

impl Typhon {
    /// Declares the summon model, the effect meshes, the tube images, the smoke banks and the fragment meshes.
    pub(crate) const ASSETS: &'static [EffectAsset] = &[
        EffectAsset::Model(ModelSource {
            asset: ModelAssetId(0),
            prefix: "ff7/data/battle/tupondat",
        }),
        mesh(EYE_1, "ff7/data/battle/eye_1.rsd", true),
        EffectAsset::Mesh(MeshSource {
            scale: 200.0,
            cull: false,
            ..MeshSource::new(SKY_1.0, "ff7/data/battle/sky_1.rsd", MeshBlend::Source)
        }),
        mesh(WIND_1, "ff7/data/battle/summon/tupon/wind_1.rsd", false),
        mesh(WIND_2, "ff7/data/battle/summon/tupon/wind_2.rsd", false),
        fragment::mesh(0),
        fragment::mesh(1),
        fragment::mesh(2),
        tube::TUPON1R_IMAGE,
        tube::TUPON2R_IMAGE,
        smoke::bank(0),
        smoke::bank(1),
        smoke::bank(2),
        smoke::bank(3),
        smoke::bank(4),
        smoke::bank(5),
        smoke::bank(6),
        smoke::bank(7),
        smoke::bank(8),
        smoke::bank(9),
        smoke::bank(10),
        smoke::bank(11),
        smoke::bank(12),
        smoke::bank(13),
        smoke::bank(14),
        smoke::bank(15),
        smoke::bank(16),
    ];
}

/// Defines frame 0's capture slot.
const FRAME_SLOT: usize = 0;

/// Defines frame 0's origin.
const FRAME: EffectAnchor = EffectAnchor::frame(FRAME_SLOT, Vec3::ZERO);

/// Defines the camera program in frame-local Bevy axes, lasting 420 ticks.
///
/// Native `(x, y, z)` becomes Bevy `(x, -y, -z)` at scale 0.01. Interpolation
/// with four sine iterations uses shape `0x04ff`. The program advances 404
/// ticks and holds the final view 15 ticks; a zero tail ends the program after
/// 405 ticks instead.
const CAMERA: CameraProgramSource = CameraProgramSource {
    anchor: FRAME,
    follow: false,
    ticks: 420,
    commands: &[
        CameraCommand::focus(CameraMotion::Set(Vec3::ZERO)),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(50.0, 40.0, -50.0))),
        CameraCommand::focus(CameraMotion::Hold(4)),
        CameraCommand::eye(CameraMotion::Hold(4)),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 70,
            target: Vec3::new(0.0, 20.0, -25.0),
        }),
        CameraCommand::eye(CameraMotion::Distance {
            ticks: 70,
            target: Vec3::new(30.0, 150.0, -150.0),
        }),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 40.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(0.0, 40.0, -70.0))),
        CameraCommand::focus(CameraMotion::Hold(15)),
        CameraCommand::eye(CameraMotion::Hold(15)),
        CameraCommand::focus(CameraMotion::Hold(30)),
        CameraCommand::eye(CameraMotion::Hold(5)),
        CameraCommand::eye(CameraMotion::Interpolate {
            ticks: 25,
            target: Vec3::new(0.0, 40.0, -170.0),
            easing: CameraWordEasing::Shape(0x04ff),
        }),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 40.0, -20.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-150.0, 30.0, -100.0))),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 35,
            target: Vec3::new(0.0, 30.0, -20.0),
        }),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 35,
            target: Vec3::new(-150.0, 5.0, -100.0),
        }),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 15,
            target: Vec3::new(0.0, 5.0, -70.0),
        }),
        CameraCommand::eye(CameraMotion::Hold(15)),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 50,
            target: Vec3::new(0.0, 30.0, -70.0),
        }),
        CameraCommand::eye(CameraMotion::Distance {
            ticks: 50,
            target: Vec3::new(-100.0, 50.0, -250.0),
        }),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 40.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-80.0, 50.0, -80.0))),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 30,
            target: Vec3::new(0.0, 30.0, -15.0),
        }),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 30,
            target: Vec3::new(-85.0, 60.0, -100.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(35)),
        CameraCommand::eye(CameraMotion::Hold(35)),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 100.0, -70.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-300.0, 100.0, -70.0))),
        CameraCommand::focus(CameraMotion::Hold(10)),
        CameraCommand::eye(CameraMotion::Hold(10)),
        CameraCommand::focus(CameraMotion::Hold(15)),
        CameraCommand::eye(CameraMotion::Hold(15)),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 0.0, -70.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-200.0, 50.0, -70.0))),
        CameraCommand::focus(CameraMotion::Hold(20)),
        CameraCommand::eye(CameraMotion::Hold(20)),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 25,
            target: Vec3::new(0.0, 200.0, -70.0),
        }),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 25,
            target: Vec3::new(-100.0, 150.0, -70.0),
        }),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 50,
            target: Vec3::new(-30.0, 200.0, -70.0),
        }),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 50,
            target: Vec3::new(-100.0, 0.0, -20.0),
        }),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 0.0, -70.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-100.0, 50.0, -20.0))),
        CameraCommand::focus(CameraMotion::Hold(15)),
        CameraCommand::eye(CameraMotion::Hold(15)),
        CameraCommand::End,
    ],
};

/// Lists the stage color cycle as raw RGB bytes; each entry blends into the next over 16 ticks.
const CYCLE: [[f32; 3]; 6] = [
    [144.0, 144.0, 0.0],
    [176.0, 176.0, 176.0],
    [64.0, 144.0, 64.0],
    [64.0, 64.0, 64.0],
    [0.0, 144.0, 144.0],
    [160.0, 0.0, 160.0],
];

/// Returns the normalized arena color for an invocation age.
///
/// The phase is `floor(age / 16) % 6`; raw bytes divide by 255.
fn cycle_color(age: u32) -> Vec3 {
    let phase = (age / 16) as usize % CYCLE.len();
    let next = (phase + 1) % CYCLE.len();
    let fraction = (age % 16) as f32 / 16.0;
    let [r0, g0, b0] = CYCLE[phase];
    let [r1, g1, b1] = CYCLE[next];
    Vec3::new(r0, g0, b0).lerp(Vec3::new(r1, g1, b1), fraction) / 255.0
}

/// Evaluates `sin(value / 4)` on a Q12 value, a quarter-turn sine of normalized progress.
fn quarter_sine(value: i32) -> i32 {
    Q12::from_f32_trunc((Q12(value).to_f32() * FRAC_PI_2).sin()).0
}

/// Returns the overlay ramp duration as a nonzero battle frame count.
fn ramp(updates: u8) -> Result<NonZeroU8> {
    NonZeroU8::new(updates).context("overlay ramp duration is zero")
}

/// Returns the Q12 view pitch at an inversion age in `0..=120`.
///
/// Ages 0..9 rise to `0x800` (a half turn): with `p = (age + 1) * 4096 / 10`
/// and `q` eased twice from `4096 - p`, the pitch is
/// `(((4096 - q) * 0xa00 + p * 0x600) >> 12) * 0x800 >> 12`. Ages 10..19
/// alternate around `0x800` by `((0xffb - (age - 10) * 4096 / 15) * 32) >> 12`.
/// Ages 20..119 hold `0x800`; age 120 clears the pitch.
fn inversion_pitch(age: i32) -> i32 {
    match age {
        0..10 => {
            let p = Q12::ratio(age + 1, 10).0;
            let q = quarter_sine(quarter_sine(4096 - p));
            Q12(Q12((4096 - q) * 0xa00 + p * 0x600).floor()).mul(0x800)
        }
        10..20 => {
            let shake = Q12(0xffb - Q12::ratio(age - 10, 15).0).mul(32);
            if (age - 10) % 2 == 0 {
                0x800 - shake
            } else {
                0x800 + shake
            }
        }
        20..120 => 0x800,
        _ => 0,
    }
}

/// Builds the 121-tick view rotation that turns the picture upside down.
///
/// A pitch about native X keeps its angle about Bevy X because native Y and Z
/// both flip. The rotation turns the eye and up axis about the camera focus.
fn inversion() -> CameraRecipe {
    let samples = (0..=120)
        .map(|age| CameraOffset {
            turn: Quat::from_rotation_x((inversion_pitch(age) as f32) * Angle::RADIANS_PER_UNIT),
            ..CameraOffset::ZERO
        })
        .collect::<Vec<_>>();
    CameraRecipe {
        ticks: 121,
        samples: Cow::Owned(samples),
    }
}

/// Returns a mesh sample with frame-local translation, rotation, scale and opacity.
fn pose(translation: Vec3, rotation: Quat, scale: Vec3, opacity: f32) -> MeshSample {
    MeshSample {
        transform: Transform {
            translation,
            rotation,
            scale,
        },
        opacity: opacity.clamp(0.0, 1.0),
        ..MeshSample::IDENTITY
    }
}

/// Returns the wind ending's X/Z growth for an ending age in `0..=9`.
///
/// Progress `j * 4096 / 10` passes three quarter-turn sines and adds to `0x1000`.
fn ending_growth(ending: i32) -> f32 {
    let mut eased = Q12::ratio(ending, 10).0;
    for _ in 0..3 {
        eased = quarter_sine(eased);
    }
    Q12(4096 + eased).to_f32()
}

/// Supplies the random birth values of a wind child in native units.
struct WindBirth {
    /// Emitter age at birth, compared with 90 to select the ending branch.
    birth: i32,
    /// Native frame-local X/Z position on the emitter circle.
    ground: Vec2,
    /// Native frame-local Y position at birth.
    height: f32,
    /// Native Y velocity per tick; positive moves down.
    rise: f32,
    /// Q12 uniform scale at birth.
    scale: f32,
    /// Q12 X, Y and Z angles at birth.
    angles: Vec3,
}

/// Builds a `WIND_1` streak that rises, turns and fades over 15 ticks.
///
/// It fades in over 5 ticks, holds 5 and fades out over 5 while its scale
/// shrinks to half. Once birth age plus local age reaches 90, a ten-tick ending
/// fades it out and widens X/Z by [`ending_growth`]. The yaw byte grows by 16
/// (Q12 256) per tick.
fn wind_1(birth: &WindBirth) -> MeshRecipe {
    let mut samples = Vec::new();
    for age in 0..25i32 {
        let (opacity, scale) = if birth.birth + age < 90 {
            if age >= 15 {
                break;
            }
            let fade = match age {
                0..5 => 1.0 - age as f32 / 5.0,
                5..10 => 0.0,
                _ => (age - 10) as f32 / 5.0,
            };
            let shrink = birth.scale * (1.0 - age as f32 / 15.0 * 0.5) / 4096.0;
            (1.0 - fade, Vec3::splat(shrink))
        } else {
            let ending = birth.birth + age - 90;
            if ending > 9 {
                break;
            }
            let width = birth.scale * ending_growth(ending) / 4096.0;
            (
                1.0 - ending as f32 / 10.0,
                Vec3::new(width, birth.scale / 4096.0, width),
            )
        };
        let yaw = ((birth.angles.y as i32 / 16 + 16 * age) & 255) * 16;
        samples.push(pose(
            world_vec(Vec3::new(
                birth.ground.x,
                birth.height + birth.rise * age as f32,
                birth.ground.y,
            )),
            euler_yxz(Vec3::new(birth.angles.x, yaw as f32, birth.angles.z)),
            scale,
            opacity,
        ));
    }
    MeshRecipe {
        mesh: WIND_1,
        anchor: FRAME,
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Builds a `WIND_2` ring that turns in place over 30 ticks.
///
/// It fades in over 10 ticks, holds 10 and fades out over 10 with Q12 Y scale
/// `0x400`. Once birth age plus local age reaches 90, a ten-tick ending fades
/// it out and widens X/Z by [`ending_growth`]. The yaw grows by 64 Q12 per tick.
fn wind_2(birth: &WindBirth) -> MeshRecipe {
    let mut samples = Vec::new();
    for age in 0..40i32 {
        let (opacity, width) = if birth.birth + age < 90 {
            if age >= 30 {
                break;
            }
            let fade = match age {
                0..10 => 1.0 - age as f32 / 10.0,
                10..20 => 0.0,
                _ => (age - 20) as f32 / 10.0,
            };
            (1.0 - fade, birth.scale / 4096.0)
        } else {
            let ending = birth.birth + age - 90;
            if ending > 9 {
                break;
            }
            (
                1.0 - ending as f32 / 10.0,
                birth.scale * ending_growth(ending) / 4096.0,
            )
        };
        samples.push(pose(
            world_vec(Vec3::new(birth.ground.x, birth.height, birth.ground.y)),
            euler_yxz(Vec3::new(0.0, birth.angles.y + 64.0 * age as f32, 0.0)),
            Vec3::new(width, 0.25, width),
            opacity,
        ));
    }
    MeshRecipe {
        mesh: WIND_2,
        anchor: FRAME,
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Builds the eye flash at native frame-local `(x, -4400, 400)` over 15 ticks.
///
/// Q12 scale grows as `age * 0x800 / 3` over ages 0..2 and shrinks as
/// `(4096 - (age - 3) * 4096 / 12) * 0x800 >> 12` over 3..14 while it fades out.
fn eye(x: f32) -> MeshRecipe {
    let samples = (0..15)
        .map(|age| {
            let (scale, opacity) = if age < 3 {
                (age as f32 * 2048.0 / 3.0, 1.0)
            } else {
                let rest = 4096.0 - (age - 3) as f32 * 4096.0 / 12.0;
                (rest * 2048.0 / 4096.0, rest / 4096.0)
            };
            pose(
                world_vec(Vec3::new(x, -4400.0, 400.0)),
                Quat::IDENTITY,
                Vec3::splat(scale / 4096.0),
                opacity,
            )
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: EYE_1,
        anchor: FRAME,
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Builds the sky at native frame-local `(0, -20000, 7000)` over 120 ticks.
///
/// Q12 scale is 16384. The sky turns about Y by 16 Q12 per tick.
fn sky() -> MeshRecipe {
    let samples = (0..120)
        .map(|age| {
            pose(
                world_vec(Vec3::new(0.0, -20000.0, 7000.0)),
                euler_yxz(Vec3::new(0.0, 16.0 * age as f32, 0.0)),
                Vec3::splat(4.0),
                1.0,
            )
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: SKY_1,
        anchor: FRAME,
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Defines the model lifetime in ticks, from age 74 through 307.
const MODEL_TICKS: usize = 234;

/// Defines the model age at which the view inversion starts (invocation age 284).
const MODEL_INVERSION: usize = 210;

/// Defines the camera focus during the model's inversion ages in frame-local Bevy axes.
///
/// The program sets native focus `(0, -10000, 7000)` at age 284 and holds it
/// through 308.
const INVERSION_FOCUS: Vec3 = Vec3::new(0.0, 100.0, -70.0);

/// Returns frame 0's world position and rotation.
///
/// `origin` is the invocation's world position and `forward` the world Z sign
/// of frame forward; frame 0 lies 70 world units along it on the world Z axis.
fn placement(origin: Vec3, forward: f32) -> (Vec3, Quat) {
    let facing = if forward < 0.0 {
        Quat::from_rotation_y(PI)
    } else {
        Quat::IDENTITY
    };
    (Vec3::new(0.0, 0.0, origin.z + 70.0 * forward), facing)
}

/// Builds the Typhon model at native frame-local height -3000 over [`MODEL_TICKS`] ticks.
///
/// Q12 scale `0x0c00` gives 0.75; the model turns by yaw `0x800`, a half turn
/// about frame Y. Its first tick shows it at native height -20000. Ticks 1..4
/// draw it black and additive; ticks 5..13 raise the native fade control
/// `255 - ((0x1000 - floor((age - 5) * 4096 / 10)) >> 4)` toward 230 while it
/// stays additive; from tick 14 it draws opaque at RGB scale 230/255.
///
/// From model age [`MODEL_INVERSION`] the model takes the inverse of the view
/// turn: its world pose becomes `focus + turn⁻¹ * birth_position`, turned by
/// `turn⁻¹`. The birth position is the world position about the world origin,
/// not about the focus. `frame` and `facing` are frame 0's world position and
/// rotation. Without `counter_turn` (stage style 2) the model keeps its rest
/// pose and turns with the stage.
fn model(frame: Vec3, facing: Quat, counter_turn: bool) -> ModelRecipe {
    // The yaw 0x800 is a half turn about frame Y.
    let birth = Quat::from_xyzw(0.0, 1.0, 0.0, 0.0);
    let scale = Vec3::splat(0.75);
    let poses = (0..MODEL_TICKS)
        .map(|age| {
            if age == 0 {
                return Transform {
                    translation: world_vec(Vec3::new(0.0, -20000.0, 0.0)),
                    rotation: birth,
                    scale,
                };
            }
            let rest = world_vec(Vec3::new(0.0, -3000.0, 0.0));
            let Some(inversion) = age.checked_sub(MODEL_INVERSION).filter(|_| counter_turn) else {
                return Transform {
                    translation: rest,
                    rotation: birth,
                    scale,
                };
            };
            // The model counter-turns about native X; native Y and Z both flip, so
            // the angle about Bevy X keeps its sign.
            let back = Quat::from_rotation_x(-Angle(inversion_pitch(inversion as i32)).radians());
            let focus = frame + facing * INVERSION_FOCUS;
            let world = focus + back * (frame + facing * rest);
            Transform {
                translation: facing.inverse() * (world - frame),
                rotation: (facing.inverse() * back * facing * birth).normalize(),
                scale,
            }
        })
        .collect::<Vec<_>>();
    let shades = (0..15)
        .map(|age| {
            if age == 0 {
                return ModelShade {
                    tint: Vec4::ZERO,
                    additive: false,
                };
            }
            let fade = if age < 5 {
                0x1000
            } else {
                0x1000 - Q12::ratio(age - 5, 10).0
            };
            ModelShade {
                tint: color::keep(color::inverse_level(fade)),
                additive: age < 14,
            }
        })
        .collect::<Vec<_>>();
    ModelRecipe {
        asset: ModelAssetId(0),
        slot: ModelSlot(0),
        ticks: MODEL_TICKS as u16,
        anchor: FRAME,
        poses: Cow::Owned(poses),
        shades: Cow::Owned(shades),
        ..ModelRecipe::DEFAULT
    }
}

/// Builds the wind children born at an emitter age in `0..=84`.
///
/// With `p = floor(age * 4096 / 60)` (4096 from age 60), the scale factor is
/// `0x400 + (p * 0xc00 >> 12)` and the birth rates are `128 + (p * 128 >> 12)`
/// for `WIND_1` and `16 + (p * 48 >> 12)` for `WIND_2`. Each rate `r` gives
/// `floor((((r * age) & 255) + r) / 256)` births at this age.
fn winds(context: &mut EffectContext, age: i32) -> Vec<MeshRecipe> {
    let p = if age < 60 {
        Q12::ratio(age, 60).0
    } else {
        4096
    };
    let factor = 0x400 + Q12(p).mul(0xc00);
    let mut recipes = Vec::new();
    for first in [true, false] {
        let rate = if first {
            128 + Q12(p).mul(128)
        } else {
            16 + Q12(p).mul(48)
        };
        let count = (((rate * age) & 255) + rate) / 256;
        for _ in 0..count {
            let random = &mut context.random;
            let radius = random.random_range(0..if first { 300 } else { 200 }) as f32;
            let angle = Angle(random.random_range(0..4096)).radians();
            let height = Q12(p).mul(random.random_range(0..4000) - 8000);
            let birth = if first {
                WindBirth {
                    birth: age,
                    ground: Vec2::new(angle.cos(), angle.sin()) * radius,
                    height: height as f32,
                    rise: Q12(p).mul(random.random_range(0..20) + 30) as f32,
                    scale: Q12(factor).mul(random.random_range(0..0x200) + 0x700) as f32,
                    // Signed pitch and roll bytes ((random & 63) - 32) >> 4 scale by 16 to Q12.
                    angles: Vec3::new(
                        (((random.random_range(0..64) - 32) >> 4) * 16) as f32,
                        (random.random_range(0..256) * 16) as f32,
                        (((random.random_range(0..64) - 32) >> 4) * 16) as f32,
                    ),
                }
            } else {
                WindBirth {
                    birth: age,
                    ground: Vec2::new(angle.cos(), angle.sin()) * radius,
                    height: height as f32,
                    rise: 0.0,
                    scale: Q12(factor).mul(random.random_range(0..0x250) + 0x600) as f32,
                    angles: Vec3::new(0.0, random.random_range(0..4096) as f32, 0.0),
                }
            };
            recipes.push(if first {
                wind_1(&birth)
            } else {
                wind_2(&birth)
            });
        }
    }
    recipes
}

/// Defines the logical viewport of the white background in pixels.
const VIEWPORT: Vec2 = Vec2::new(320.0, 166.0);

/// Builds the 20-tick white background behind the stage.
///
/// On age `k` every corner is black mixed toward white by `k * 0x1000 / 20`:
/// raw gray `255 * p >> 12`. The layer draws additively at the original's
/// screen depth 0.9999.
fn background() -> ScreenLayerRecipe {
    let frames = (0..20)
        .map(|age: i32| {
            let gray = color::flat(Q12::ratio(age, 20).mul(255));
            let corner = |position: Vec2| ScreenCorner {
                position,
                texel: Vec2::ZERO,
                color: Vec3::splat(gray),
                row: None,
            };
            vec![ScreenQuad {
                corners: [
                    corner(Vec2::ZERO),
                    corner(Vec2::new(VIEWPORT.x, 0.0)),
                    corner(Vec2::new(0.0, VIEWPORT.y)),
                    corner(VIEWPORT),
                ],
                scroll: None,
            }]
        })
        .collect::<Vec<_>>();
    ScreenLayerRecipe {
        texture: None,
        blend: PolygonBlend::Additive,
        depth: 0.9999,
        frames: Arc::from(frames),
        placement: ScreenPlacement::Fixed,
    }
}

impl Typhon {
    /// Selects the camera tail and schedules the hit recipients' falls and every reveal at age 0.
    ///
    /// The hit recipients fall in ascending actor order, two ticks apart from
    /// [`fall::FALL_AGE`]. A missed recipient, or one without a sampled
    /// placement, presents its result at age 405. Recipients without an
    /// outcome count as hit.
    fn schedule(&mut self, context: &mut EffectContext) {
        let hit = |index: usize| {
            context
                .outcomes
                .get(index)
                .is_none_or(|outcome| outcome.hit)
        };
        let mut hits: Vec<(u16, usize)> = Vec::new();
        for (index, point) in context.recipient_points.iter().enumerate() {
            if let (true, Some(point)) = (hit(index), point) {
                hits.push((point.identity, index));
            } else {
                // Misses and recipients without placement present with the age-405 events.
                self.queue
                    .push((405, Some(index), EffectOperation::RevealRecipient));
            }
        }
        self.tail = if (0..context.recipients).all(hit) {
            0
        } else {
            15
        };
        hits.sort_by_key(|(identity, _)| *identity);
        let (frame, facing) = placement(context.origin, self.forward);
        for (order, (_, index)) in hits.into_iter().enumerate() {
            let Some(Some(point)) = context.recipient_points.get(index) else {
                continue;
            };
            let start = fall::FALL_AGE + 2 * order as u32;
            let fall = fall::fall(
                start,
                point.placement,
                point.extent,
                frame,
                facing,
                &mut context.random,
            );
            self.queue
                .push((start, Some(index), EffectOperation::StageActors(fall.stage)));
            for (age, sprite) in fall.impacts {
                self.queue
                    .push((age, None, EffectOperation::Sprite(sprite)));
            }
            if let Some(age) = fall.reveal {
                self.queue
                    .push((age, Some(index), EffectOperation::RevealRecipient));
            }
        }
    }
}

impl EffectBehavior for Typhon {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            // Frame capture faces +Z unless the source lies at a smaller world Z than the origin.
            let source = context
                .source
                .as_ref()
                .context("Typhon requires the acting actor's position")?;
            self.forward = if source.position.z < context.origin.z {
                -1.0
            } else {
                1.0
            };
            self.schedule(context);
        }
        let winds = if (5..90).contains(&age) {
            winds(context, (age - 5) as i32)
        } else {
            Vec::new()
        };
        let mut started = Vec::new();
        if (smoke::SMOKE_AGES.0..=smoke::SMOKE_AGES.1).contains(&age) {
            for order in 0..2 {
                let puff = smoke::Puff::new(age, &mut context.random);
                // Each puff continues its draw of the previous tick.
                let key = ContinuityKey((2 * (age - smoke::SMOKE_AGES.0) + order) as u16);
                for step in 0..16 {
                    if let Some(sprite) = puff.sprite(age + step) {
                        let draw = ParticleRecipe {
                            sprite,
                            continuity: Some(key),
                            ..ParticleRecipe::DEFAULT
                        };
                        self.queue
                            .push((age + step, None, EffectOperation::ParticleBurst(draw)));
                    }
                }
            }
        }
        if (170..220).contains(&age) {
            for _ in 0..2 {
                started.push(EffectOperation::Mesh(fragment::short(&mut context.random)));
            }
        }
        if (310..360).contains(&age) {
            for _ in 0..5 {
                let late = fragment::Late::new(age, &mut context.random);
                if let Some(ring) = late.ring() {
                    started.push(ring);
                }
                let (clip, impacts) = late.flight(&mut context.random);
                // Private births draw from the next battle frame.
                if let Some(clip) = clip {
                    self.queue
                        .push((age + 1, None, EffectOperation::Mesh(clip)));
                }
                for (impact, sprite) in impacts {
                    self.queue
                        .push((impact, None, EffectOperation::Sprite(sprite)));
                }
            }
        }
        if age == 170 {
            for trail in tube::tube(&FRAME, &mut context.random) {
                started.push(EffectOperation::QuadTrail(trail));
            }
        }
        let due: Vec<_> = self
            .queue
            .iter()
            .filter(|(start, _, _)| *start == age)
            .map(|(_, recipient, operation)| (*recipient, operation.clone()))
            .collect();
        self.queue.retain(|(start, _, _)| *start > age);
        for (recipient, operation) in due {
            context.branch(recipient, 0).start(operation)?;
        }
        let origin = context.origin;
        let auxiliary_on_stage = context.auxiliary_on_stage;
        let mut effect = context.branch(None, 0);
        effect.start_all(started)?;
        if age < 404 {
            // Native stage fade reaches 0x1000 over five updates: full weight on the cycle color.
            effect.start(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(vec![((age + 1) as f32 / 5.0).min(1.0)]),
                    color: cycle_color(age),
                },
                target: ArenaTarget::Mix,
            })?;
        }
        for recipe in winds {
            effect.start(EffectOperation::Mesh(recipe))?;
        }
        // Sound variants 0..3 play the triplets 0x21a..0x225.
        let sounds: &[u16] = match age {
            5 => &[538, 539, 540],
            120 => &[541, 542, 543],
            280 => &[544, 545, 546],
            310 => &[547, 548, 549],
            _ => &[],
        };
        for sound in sounds {
            effect.start(EffectOperation::Sound {
                voice: SoundVoice::Group,
                recipe: SoundRecipe::center(*sound),
            })?;
        }
        match age {
            0 => {
                // Native center offset 7000 converts to 70 world units along the captured heading.
                effect.start(EffectOperation::CaptureFrame(FrameRecipe::along_z(
                    FRAME_SLOT,
                    EffectAnchor::INVOCATION,
                    EffectAnchor::source(PointSelection::Index(0)),
                    70.0,
                )))?;
                // The program advances 404 ticks; the tail holds the final view.
                effect.start(EffectOperation::WordCamera(
                    CameraProgramSource {
                        ticks: 405 + self.tail,
                        ..CAMERA
                    }
                    .load()?,
                ))?;
            }
            74 => {
                let (frame, facing) = placement(origin, self.forward);
                effect.start(EffectOperation::Model(model(
                    frame,
                    facing,
                    !auxiliary_on_stage,
                )))?
            }
            75 => {
                effect.start(EffectOperation::Mesh(eye(-400.0)))?;
                effect.start(EffectOperation::Mesh(eye(400.0)))?;
            }
            fragment::CAPTURE_AGE => {
                effect.start(EffectOperation::CaptureImage(fragment::capture()))?
            }
            280 => effect.start(EffectOperation::ScreenOverlay(OverlayRamp::Rise {
                updates: ramp(4)?,
            }))?,
            284 => {
                effect.start(EffectOperation::ScreenOverlay(OverlayRamp::Reverse {
                    updates: ramp(4)?,
                }))?;
                effect.start(EffectOperation::Camera(inversion()))?;
            }
            285 => effect.start(EffectOperation::Mesh(sky()))?,
            310 => effect.start(EffectOperation::ScreenLayer(background()))?,
            // The background sets stage flag 4 after its 20 ticks; age 404 clears it.
            330 => effect.start(EffectOperation::hide_arena_meshes(
                (fall::RESTORE_AGE - 330) as u16,
                ArenaMeshes::Sky,
            ))?,
            380 => effect.start(EffectOperation::ScreenOverlay(OverlayRamp::Rise {
                updates: ramp(15)?,
            }))?,
            405 => effect.start(EffectOperation::ScreenOverlay(OverlayRamp::Reverse {
                updates: ramp(5)?,
            }))?,
            _ => {}
        }
        Ok(Flow::until(age >= 405 + u32::from(self.tail)))
    }
}
