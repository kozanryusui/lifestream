//! Defines Hades's ritual circle, stone columns, cauldron light and target curses.
//!
//! [`Hades`] darkens the arena, lights four flames around the frame, opens a
//! magic circle with smoke, raises four stone columns, hangs a cauldron light
//! on a rope, shows the summon model behind erupting smoke and wraps each
//! result recipient in curse geometry. Runtime controllers own the model,
//! meshes, sprites and the arena fade.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Captures the frames; darkens the arena over eight ticks. |
//! | 7, 13, 18, 22 | Lights a flame on the ring; flames burn until 376. |
//! | 25 | Starts two curved ribbons that sweep around the ring and draw through 85. |
//! | 61 | Opens the magic circle through a radial clip over 14 ticks; smoke spreads from 62 through 130. |
//! | 75..=148 | Shakes the scene vertically; the circle turns and its wall rises over 83..=114. |
//! | 117..=135 | Raises four stone columns through a height clip with smoke. |
//! | 177 | Hangs the cauldron light and rope with four flames. |
//! | 207..=223 | Births burst strips on the magic circle; each draws for four to seven ticks. |
//! | 214..=242 | Raises a ring wall of three Gouraud ring sections that turns from blue to white and fades. |
//! | 231 | Shows Hades; smoke rises around the summon until 375. |
//! | 347 | Erupts smoke meshes every six ticks; red and blue smoke rises from 348 through 376. |
//! | 376 | Removes Hades and ends the persistent visuals. |
//! | 378..=445 | Force smoke flows from the summon toward the targets. |
//! | 378 + 2r | Wraps recipient r in five curse meshes, eleven ticks apart. |
//! | 417 | Reveals result recipients. |
//! | 443 | Clears the arena over eight ticks and returns. |
//!
//! [`smoke`] simulates the five smoke pools.
//!
//! # Differences
//!
//! - Every cast uses the first cast's state. The original keeps the ring wall
//!   colors and the yaws of the center and summon spaces between casts (shared
//!   state between casts).

mod data;
mod ribbon;
mod smoke;

use super::Summon;
use lifestream_battle::authoring::recipe::StageRamp;
use lifestream_battle::authoring::{color, BATTLE_SCALE};
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};

use lifestream_battle::authoring::{
    asset::{
        ClipRule, EffectAsset, LmdGeometry, LmdSource, MeshSource, ModelSource, ShapeSource,
        SpriteFrames, SpriteSource, SpriteTextures,
    },
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        ArenaFadeRecipe, ArenaTarget, CameraCommand, CameraMotion, CameraOffset,
        CameraProgramSource, CameraRecipe, EffectAnchor, EffectOperation, FrameHeading,
        FrameRecipe, FrameSlot, MeshAnimation, MeshAssetId, MeshMotion, MeshRecipe, MeshSample,
        ModelAssetId, ModelRecipe, ModelSlot, ParticleRecipe, PointSelection, Polygon,
        PolygonRecipe, PolygonShape, PolygonVertex, QuadTrailRecipe, SoundRecipe, SoundVoice,
        SpriteAssetId, SpriteChoice, SpriteColor, SpritePlayback, SpriteRecipe, SpriteScale,
    },
    schema::{EffectScript, EffectScriptEntry},
    table::MeshTable,
};
use lifestream_render::model::ModelDepth;

use anyhow::Result;
use bevy::prelude::*;
use rand::{rngs::SmallRng, RngExt};
use ribbon::{BurstStrip, CurvedRibbon, CURVE_LAST};
use smoke::{Burst, Pool, Puff, Spread};
use std::{borrow::Cow, sync::Arc};

/// Declares Hades's action entry, framed between the invocation and the source actor.
pub(crate) static HADES: EffectScript = EffectScript {
    name: "hades",
    assets: Hades::ASSETS,
    entries: &EffectScriptEntry::start(&HADES_START),
};

/// Supplies the state cloned at each Hades invocation.
static HADES_START: Summon<Hades> = Summon::new(Hades {
    bursts: Vec::new(),
    burst_rate: 1,
    // The circle emitter starts at four births and native speed base 190, the
    // column emitters at two births and 110.
    circle: Spread::new(4, 190),
    columns: [
        Spread::new(2, 110),
        Spread::new(2, 110),
        Spread::new(2, 110),
        Spread::new(2, 110),
    ],
    summon: Pool::new(200),
    rising: Pool::new(300),
    forced: Pool::new(430),
});

/// Plays Hades's ritual circle, columns, cauldron light, smoke and curses.
///
/// Frame 0 projects the invocation onto the world Z axis and moves 55 world units
/// along the signed world Z direction toward source actor 0. Frame 1 sits at frame
/// 0 and faces away from source actor 0, so its axes are the original's center axes
/// converted to Bevy as `(x, -y, -z)`: native +Z points toward source actor 0.
/// Every placement uses frame 1.
#[derive(Clone)]
pub(crate) struct Hades {
    /// Invocation-owned last drawing ages of the live burst strips.
    bursts: Vec<u32>,
    /// Invocation-owned burst strip births per emitter frame, before the cap of five.
    burst_rate: u32,
    /// Invocation-owned smoke emitter of the magic circle.
    circle: Spread,
    /// Invocation-owned smoke emitters of the stone columns, in [`COLUMNS`] order.
    columns: [Spread; 4],
    /// Invocation-owned records of the smoke around the summon.
    summon: Pool,
    /// Invocation-owned records of the red and blue rising smoke.
    rising: Pool,
    /// Invocation-owned records of the force smoke.
    forced: Pool,
}

/// Identifies the frame that every placement uses.
const FRAME_SLOT: usize = 1;

/// Defines the age that starts the burst strip emitter.
const BURST_START: u32 = 205;

/// Identifies the magic circle mesh.
const MAGIC: usize = 0;
/// Identifies the stone column mesh.
const STONE: usize = 1;
/// Identifies the curse mesh drawn around each recipient.
const CURSE: usize = 2;
/// Identifies the `ERUPT_2` mesh.
const ERUPT: usize = 3;
/// Identifies the `LIGHT_1` cauldron mesh.
const LIGHT_1: usize = 4;
/// Identifies the `LIGHT_2` flame light mesh.
const LIGHT_2: usize = 5;
/// Identifies the `ROPE_1` mesh.
const ROPE: usize = 6;
/// Places the `LIGHT_1` cauldron: native translation `(0, 2100 - 6600, 0)` converts to Bevy `(0, 45, 0)`.
const LIGHT_CENTER: Vec3 = Vec3::new(0.0, 45.0, 0.0);
/// Scales the `LIGHT_1` cauldron: Q12 `0x1656 / 0x1000`.
const LIGHT_SCALE: f32 = 5718.0 / 4096.0;
/// Identifies the additive `LIGHT_1` copy that fades the cauldron in.
const LIGHT_1_FADE: usize = 7;
/// Defines the fade-in of the additive `LIGHT_1` copy in battle frames.
const LIGHT_FADE_TICKS: u32 = 12;
/// Defines the age that starts the opaque `LIGHT_1` copy, after the fade-in from age 177.
const LIGHT_SOLID_AGE: u32 = 177 + LIGHT_FADE_TICKS;

/// Identifies the `FIRE_1` flame bank.
const FIRE: usize = 0;
/// Identifies the `SMOKE_1` smoke bank.
const SMOKE: usize = 1;
/// Identifies the first of seven `SMOKE_1` banks that start their group cycle at groups 1 through 7.
const FIRST_SMOKE: usize = 2;

/// Lists the 16-group smoke cycles that start at groups 1 through 7.
static SMOKE_CYCLES: [[usize; 16]; 7] = {
    let mut cycles = [[0; 16]; 7];
    let mut start = 0;
    while start < 7 {
        let mut group = 0;
        while group < 16 {
            cycles[start][group] = (start + 1 + group) % 16;
            group += 1;
        }
        start += 1;
    }
    cycles
};

/// Declares a `SMOKE_1` bank that cycles from a selected group.
const fn smoke_cycle(asset: usize, groups: &'static [usize]) -> EffectAsset {
    EffectAsset::Sprite(SpriteSource::new(
        asset,
        "ff7/data/battle/summon/hardeath/smoke_1.s",
        SpriteTextures::Single("ff7/data/battle/summon/hardeath/smoke_1.tex"),
        SpriteFrames::Indices(groups),
        EffectBlend::Additive,
    ))
}

/// Defines the age at which the stop flag ends the persistent visuals.
const STOP: u32 = 376;

impl Hades {
    /// Declares the summon model, circle, column, curse, erupt, light and rope meshes and the fire and smoke banks.
    pub(crate) const ASSETS: &'static [EffectAsset] = &[
        EffectAsset::Model(ModelSource {
            asset: ModelAssetId(0),
            prefix: "ff7/data/battle/hadesdat",
        }),
        // Triangles shorten toward the circle center; the shape weight is the radial limit.
        EffectAsset::Lmd(LmdSource {
            shape: Some(ShapeSource::Clip(ClipRule::Fan)),
            ..lmd(
                MAGIC,
                &data::MAGIC,
                Some("ff7/data/battle/magic_a.tex"),
                EffectBlend::Opaque,
            )
        }),
        // The shape weight is the reveal height; a moved quad corner sits one
        // native unit, 0.01 mesh-local units, below it.
        EffectAsset::Lmd(LmdSource {
            shape: Some(ShapeSource::Clip(ClipRule::Height { margin: 0.01 })),
            ..lmd(
                STONE,
                &data::STONE,
                Some("ff7/data/battle/summon/hardeath/stone.tex"),
                EffectBlend::Opaque,
            )
        }),
        EffectAsset::Lmd(lmd(CURSE, &data::CURSE, None, EffectBlend::Additive)),
        // Descriptor parameter 0x19 selects the mesh multiplier 25.
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(
                ERUPT,
                "ff7/data/battle/erupt_2.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            texture_directory: Some("ff7/data/battle"),
            ..MeshSource::new(
                LIGHT_1,
                "ff7/data/battle/summon/hardeath/light_1.rsd",
                MeshBlend::Fixed(EffectBlend::Opaque),
            )
        }),
        // Descriptor 9 draws the fade-in additively; descriptor 8 draws the light opaque.
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            texture_directory: Some("ff7/data/battle"),
            ..MeshSource::new(
                LIGHT_1_FADE,
                "ff7/data/battle/summon/hardeath/light_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(
                LIGHT_2,
                "ff7/data/battle/summon/hardeath/light_2.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(
                ROPE,
                "ff7/data/battle/rope_1.rsd",
                MeshBlend::Fixed(EffectBlend::Opaque),
            )
        }),
        // The table's texture origins subtract V 128 so that they address the 256 x 64 image.
        EffectAsset::Sprite(SpriteSource::table(
            FIRE,
            &data::FIRE,
            SpriteTextures::Single("ff7/data/battle/summon/hardeath/fire_1.tex"),
            SpriteFrames::Range { start: 0, end: 8 },
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            SMOKE,
            "ff7/data/battle/summon/hardeath/smoke_1.s",
            SpriteTextures::Single("ff7/data/battle/summon/hardeath/smoke_1.tex"),
            SpriteFrames::Range { start: 0, end: 16 },
            EffectBlend::Additive,
        )),
        // Force smoke starts its group cycle at its random state 1 through 7.
        smoke_cycle(FIRST_SMOKE, &SMOKE_CYCLES[0]),
        smoke_cycle(FIRST_SMOKE + 1, &SMOKE_CYCLES[1]),
        smoke_cycle(FIRST_SMOKE + 2, &SMOKE_CYCLES[2]),
        smoke_cycle(FIRST_SMOKE + 3, &SMOKE_CYCLES[3]),
        smoke_cycle(FIRST_SMOKE + 4, &SMOKE_CYCLES[4]),
        smoke_cycle(FIRST_SMOKE + 5, &SMOKE_CYCLES[5]),
        smoke_cycle(FIRST_SMOKE + 6, &SMOKE_CYCLES[6]),
    ];
}

/// Declares a mesh table with an optional texture.
const fn lmd(
    asset: usize,
    mesh: &'static MeshTable,
    texture: Option<&'static str>,
    blend: EffectBlend,
) -> LmdSource {
    LmdSource {
        asset: MeshAssetId(asset),
        mesh: LmdGeometry::Table(mesh),
        uv_size: None,
        held_quads: 0,
        texture,
        shape: None,
        scale: 1.0,
        blend,
        depth: ModelDepth::Automatic,
        palette: 0,
    }
}

/// Defines the placement frame's origin.
const FRAME: EffectAnchor = EffectAnchor::frame(FRAME_SLOT, Vec3::ZERO);

/// Defines the camera program in frame-local Bevy axes.
///
/// Native `(x, y, z)` becomes Bevy `(x, -y, -z)` at scale 0.01.
const CAMERA: CameraProgramSource = CameraProgramSource {
    anchor: FRAME,
    follow: false,
    ticks: 453,
    commands: &[
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 0.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(70.0, 20.0, -70.0))),
        CameraCommand::focus(CameraMotion::Hold(22)),
        CameraCommand::eye(CameraMotion::Hold(22)),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 0.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(70.0, 20.0, -70.0))),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 33,
            target: Vec3::new(0.0, 0.0, 0.0),
        }),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 33,
            target: Vec3::new(70.0, 50.0, -100.0),
        }),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 0.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(0.0, 50.0, 80.0))),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 60,
            target: Vec3::new(0.0, 0.0, 0.0),
        }),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 60,
            target: Vec3::new(0.0, 150.0, 150.0),
        }),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 0.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-30.0, 20.0, 150.0))),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 60,
            target: Vec3::new(0.0, 0.0, 0.0),
        }),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 60,
            target: Vec3::new(30.0, 20.0, 150.0),
        }),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 50.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-30.0, 20.0, 130.0))),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 60,
            target: Vec3::new(0.0, 10.0, 0.0),
        }),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 60,
            target: Vec3::new(0.0, 20.0, 130.0),
        }),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 10.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(0.0, 20.0, 130.0))),
        CameraCommand::focus(CameraMotion::Hold(16)),
        CameraCommand::eye(CameraMotion::Hold(16)),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 23.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(0.0, 23.0, 10.0))),
        CameraCommand::focus(CameraMotion::Hold(24)),
        CameraCommand::eye(CameraMotion::Hold(24)),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 20.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(42.0, 56.0, -42.0))),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 70,
            target: Vec3::new(0.0, 20.0, 0.0),
        }),
        CameraCommand::eye(CameraMotion::Distance {
            ticks: 70,
            target: Vec3::new(0.0, 18.0, 15.0),
        }),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 20.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(0.0, 18.0, 15.0))),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 20,
            target: Vec3::new(0.0, 20.0, 0.0),
        }),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 20,
            target: Vec3::new(0.0, 30.0, 100.0),
        }),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 20.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(0.0, 30.0, 100.0))),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 12,
            target: Vec3::new(0.0, 20.0, 0.0),
        }),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 12,
            target: Vec3::new(0.0, 30.0, 100.0),
        }),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 0.0, 50.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(50.0, 66.0, -30.0))),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 76,
            target: Vec3::new(0.0, 0.0, 50.0),
        }),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 76,
            target: Vec3::new(50.0, 30.0, -60.0),
        }),
        CameraCommand::End,
    ],
};

/// Lists the column positions in Bevy local units, their native heights and Q12 yaws.
const COLUMNS: [(Vec3, f32, f32); 4] = [
    (Vec3::new(28.0, 0.0, -28.0), 4000.0, 2600.0),
    (Vec3::new(-28.0, 0.0, 28.0), 3700.0, 512.0),
    (Vec3::new(28.0, 0.0, 28.0), 3700.0, 3600.0),
    (Vec3::new(-28.0, 0.0, -28.0), 3800.0, 1600.0),
];

/// Darkens the stage to Q12 `0xa80` in eight frames, holds and lightens it from Q12 `0xc00` at age 443 by `0x180` per frame.
const DARKNESS: StageRamp = StageRamp {
    delay: 0,
    rise_step: 0x180 << 16,
    rise_frames: 8,
    hold: 0xa80,
    fall_age: 443,
    fall_from: 0xc00 << 16,
    fall_step: 0x180 << 16,
};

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

/// Returns `ticks` samples of the `LIGHT_1` cauldron and the rope.
fn light(ticks: u32) -> Vec<MeshSample> {
    (0..ticks)
        .map(|_| pose(LIGHT_CENTER, Quat::IDENTITY, Vec3::splat(LIGHT_SCALE), 1.0))
        .collect()
}

/// Builds a frame-anchored mesh clip from per-tick samples.
fn clip(mesh: usize, anchor: EffectAnchor, samples: Vec<MeshSample>) -> MeshRecipe {
    MeshRecipe {
        mesh: MeshAssetId(mesh),
        anchor,
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Returns the magic circle's samples from its first draw until the stop flag.
///
/// The radial limit is 0 through local age 2, grows by 120 per tick from age 3
/// and is `0x60e` from age 15, beyond the 1500-unit radius. From age 22 the
/// yaw adds a velocity of 76 that loses an eighth after each tick, and the Y
/// scale grows by `0x9d` per tick for 32 ticks, which raises the ring wall.
/// X/Z scale is `0x2000`. The shape weight is the native limit converted by 0.01.
fn circle() -> Vec<MeshSample> {
    let (mut turn, mut speed, mut tall) = (0i32, 76i32, 0i32);
    (0..STOP - 61)
        .map(|age| {
            let limit = match age {
                0..=2 => 0,
                3..=14 => (age as i32 - 2) * 120,
                _ => 0x60e,
            };
            // A zero Y scale collapses the transform; one Q12 step keeps the flat circle drawn.
            let sample = MeshSample {
                shape: limit as f32 * 0.01,
                ..pose(
                    Vec3::ZERO,
                    yaw((turn + 100) as f32),
                    Vec3::new(2.0, Q12(tall.max(1)).to_f32(), 2.0),
                    1.0,
                )
            };
            // The renderer draws before its update, so the change shows on the next tick.
            if (22..54).contains(&age) {
                turn += speed;
                speed -= speed >> 3;
                tall += 0x9d;
            }
            sample
        })
        .collect()
}

/// Returns a stone column's samples from its first draw for `ticks` ticks.
///
/// The column starts native `height` below the ground and rises with a
/// velocity of `-height / 7` that loses an eighth after each tick; the reveal
/// height starts at native -2805 with a velocity of 400 that loses an eighth
/// after each tick. Both move for 16 ticks and stop at zero. X/Z scale is
/// `520 * 0x1000 / 320` and Y scale `height * 0x1000 / 2805`.
fn column(position: Vec3, height: f32, turn: f32, ticks: usize) -> Vec<MeshSample> {
    let (mut depth, mut rise) = (height as i32, -(height as i32 / 7));
    let (mut reveal, mut open) = (-2805i32, 400i32);
    let width = 520.0 / 320.0;
    (0..ticks)
        .map(|age| {
            // Native depth Y down converts to Bevy Y up at 0.01; native reveal
            // height `r` keeps faces above native Y `r`, Bevy mesh-local `-r * 0.01`.
            let sample = MeshSample {
                shape: -reveal as f32 * 0.01,
                ..pose(
                    position - Vec3::new(0.0, depth as f32 * BATTLE_SCALE, 0.0),
                    yaw(turn),
                    Vec3::new(width, height / 2805.0, width),
                    1.0,
                )
            };
            if age < 16 {
                depth = (depth + rise).max(0);
                rise -= rise >> 3;
                reveal = (reveal + open).min(0);
                open -= open >> 3;
            }
            sample
        })
        .collect()
}

/// Converts a native Q12 yaw to a Bevy rotation; native yaw negates about Bevy Y.
fn yaw(angle: f32) -> Quat {
    Quat::from_rotation_y(-angle * Angle::RADIANS_PER_UNIT)
}

/// Builds a flame that burns at `anchor` from `age` until the stop flag.
///
/// The `FIRE_1` groups cycle at Q12 scale `0x1c20`; the raw gray rises by 10
/// per tick to 80.
fn flame(anchor: EffectAnchor, age: u32) -> ParticleRecipe {
    let ticks = (STOP - age).max(1) as u16;
    ParticleRecipe {
        sprite: SpriteRecipe {
            assets: SpriteChoice::Fixed(SpriteAssetId(FIRE)),
            playback: SpritePlayback::Cycle { ticks },
            color: SpriteColor::Fade {
                from: Vec4::new(0.0, 0.0, 0.0, 1.0),
                to: Vec4::new(
                    color::modulation(80),
                    color::modulation(80),
                    color::modulation(80),
                    1.0,
                ),
                start: 0,
                end: 8,
            },
            anchor,
            scale: SpriteScale::uniform(Q12(7200).to_f32()),
            ..SpriteRecipe::DEFAULT
        },
        ..ParticleRecipe::DEFAULT
    }
}

/// Returns the ring wall's quads for its draws at ring worker ages 1 through 29.
///
/// The worker appends ring centers at native Y 0, 0, -3400 and -6800 on its
/// ages 0, 2, 3 and 4 and joins successive rings of 32 points at radius 3000
/// with Gouraud quads. The rings sit on the circle's lifted center, native Y
/// -372. Ring `j` of `n` takes the bottom color mixed toward the top color by
/// `floor(0x1000 / (n - 1)) * j / 0x1000`. Both colors change after each draw:
///
/// | Ages after the draw | Bottom color | Top color |
/// | --- | --- | --- |
/// | 0..=4 | White | Raw `(0, 0, 0x40)` |
/// | 5..=12 | White | `(0, 0, 0x40)` mixed toward white by `(age - 4) * 0x200` |
/// | 13..=18 | White | White |
/// | 19..=28 | White mixed toward black by `(age - 19) * 0x199` | Same as bottom |
///
/// The first section joins two rings at the same height and draws nothing.
fn ring_wall() -> Vec<Polygon> {
    let heights = [0.0f32, 0.0, -3400.0, -6800.0];
    let mix = |from: Vec3, to: Vec3, control: i32| {
        let amount = Q12(control.min(0x1000)).to_f32();
        (from * (1.0 - amount) + to * amount).round()
    };
    let (white, blue) = (Vec3::splat(255.0), Vec3::new(0.0, 0.0, 64.0));
    // Colors in raw bytes for each draw age 1..=29, from the updates of the ages before it.
    let colors: Vec<(Vec3, Vec3)> = (1..=29)
        .map(|draw: i32| {
            let updated = draw - 1;
            match updated {
                0..=4 => (white, blue),
                5..=12 => (white, mix(blue, white, (updated - 4) * 0x200)),
                13..=18 => (white, white),
                _ => {
                    let faded = mix(white, Vec3::ZERO, (updated - 19) * 0x199);
                    (faded, faded)
                }
            }
        })
        .collect();
    // Native ring point k turns by (k + 1) * 0x1000 / 32 and converts to Bevy (x, -y, -z) * 0.01.
    let point = |ring: usize, index: usize| {
        let height = heights.get(ring).cloned().unwrap_or(0.0);
        yaw(((index % 32 + 1) * 128) as f32) * Vec3::new(0.0, 0.0, -30.0)
            + Vec3::new(0.0, -height * BATTLE_SCALE, 0.0)
    };
    let mut polygons = Vec::new();
    for section in 2..4usize {
        for index in 0..32 {
            // Section s exists from draw age s + 1, when the path holds s + 1 rings.
            let frames: Vec<PolygonShape> = (section + 1..=29)
                .map(|draw| {
                    let rings = draw.min(4);
                    let (bottom, top) = colors.get(draw - 1).cloned().unwrap_or_default();
                    let ramp = Q12(0x1000 / (rings as i32 - 1)).to_f32();
                    let shade = |ring: usize| {
                        color::flat_rgb(
                            (bottom * (1.0 - ramp * ring as f32) + top * ramp * ring as f32)
                                .round()
                                .as_ivec3(),
                        )
                    };
                    let corner = |ring: usize, index: usize| PolygonVertex {
                        position: point(ring, index),
                        offset: Vec2::ZERO,
                        color: shade(ring),
                    };
                    PolygonShape::Quad([
                        corner(section, index),
                        corner(section, index + 1),
                        corner(section - 1, index),
                        corner(section - 1, index + 1),
                    ])
                })
                .collect();
            polygons.push(Polygon {
                delay: section as u16,
                frames: frames.into(),
            });
        }
    }
    polygons
}

impl Hades {
    /// Births the smoke puffs that first draw at `age`.
    ///
    /// Each emitter runs one frame before its puffs first draw. The circle
    /// emitter's radius follows the circle's opening: `(250 * (m + 1) / 3) * 2 - 100`
    /// at circle age `m`, held from `m = 13`.
    fn smoke(&mut self, age: u32, random: &mut SmallRng) -> Vec<Puff> {
        let mut puffs = Vec::new();
        if let Some(frame) = age.checked_sub(62).filter(|frame| *frame < 54) {
            let opened = 250 * (frame.min(13) as i32 + 1);
            let burst = Burst {
                center: IVec2::ZERO,
                height: -110,
                drop: 40,
                radius: (opened / 3 * 2 - 100, 240),
                speed: (190, 95),
                scale: (0x600, 0xd00),
                growth: 16,
                most: 25,
                gray: 0x80,
            };
            puffs.extend(smoke::spread(&mut self.circle, &burst, age, random));
        }
        for (index, start) in [117, 125, 131, 135].into_iter().enumerate() {
            let (Some(emitter), Some((position, _, _))) =
                (self.columns.get_mut(index), COLUMNS.get(index))
            else {
                continue;
            };
            if age.checked_sub(start + 1).is_some_and(|frame| frame < 20) {
                // Bevy frame-local X/Z converts back to native (x, -z) * 100.
                let burst = Burst {
                    center: IVec2::new(
                        (position.x * 100.0).round() as i32,
                        (-position.z * 100.0).round() as i32,
                    ),
                    height: -70,
                    drop: 30,
                    radius: (180, 90),
                    speed: (110, 55),
                    scale: (0x580, 0xb80),
                    growth: -8,
                    most: 6,
                    gray: 0x68,
                };
                puffs.extend(smoke::spread(emitter, &burst, age, random));
            }
        }
        // The summon smoke emitter starts at age 231 and ends with the stop flag.
        if (232..STOP).contains(&age) {
            puffs.extend(smoke::summon(&mut self.summon, age, STOP, random));
        }
        // The rising smoke emitter runs from age 347 and stops drawing after its frame 29.
        if let Some(frame) = age.checked_sub(348).filter(|frame| *frame < 29) {
            let extra = random.random_range(0..6);
            puffs.extend(smoke::rising(
                &mut self.rising,
                frame as i32,
                extra,
                age,
                377,
                random,
            ));
        }
        // The force smoke emitter runs from age 377 and stops drawing after its frame 68.
        if let Some(frame) = age.checked_sub(378).filter(|frame| *frame < 40) {
            puffs.extend(smoke::forced(
                &mut self.forced,
                frame as i32,
                age,
                446,
                random,
            ));
        }
        puffs
    }
}

impl EffectBehavior for Hades {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let mut effect = context.branch(None, 0);
        if age < 451 {
            effect.start(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(vec![DARKNESS.weight(age)]),
                    color: Vec3::ZERO,
                },
                target: ArenaTarget::Mix,
            })?;
        }
        match age {
            0 => {
                // Native center offset 5500 converts to 55 world units along the captured heading.
                effect.start(EffectOperation::CaptureFrame(FrameRecipe::along_z(
                    0,
                    EffectAnchor::INVOCATION,
                    EffectAnchor::source(PointSelection::Index(0)),
                    55.0,
                )))?;
                // The original's center axes have native +Z toward the source. Bevy -Z is
                // native +Z, so the placement frame faces away from the source.
                effect.start(EffectOperation::CaptureFrame(FrameRecipe {
                    slot: FrameSlot(FRAME_SLOT),
                    origin: EffectAnchor::frame(0, Vec3::ZERO),
                    axes: Vec3::ONE,
                    heading: FrameHeading::Axis {
                        toward: EffectAnchor::frame(0, Vec3::NEG_Z),
                        axis: Vec3::Z,
                    },
                    offset: Vec3::ZERO,
                    reach: None,
                    floor: false,
                }))?;
                effect.start(EffectOperation::WordCamera(CAMERA.load()?))?;
            }
            25 => {
                for base in [0x400, 0xc00] {
                    effect.start(EffectOperation::QuadTrail(QuadTrailRecipe::new(
                        vec![FRAME],
                        1,
                        CURVE_LAST + 1,
                        Arc::new(CurvedRibbon { base }),
                    )))?;
                }
            }
            5 => {
                for sound in [660, 661, 662] {
                    effect.start(EffectOperation::Sound {
                        voice: SoundVoice::Group,
                        recipe: SoundRecipe::center(sound),
                    })?;
                }
            }
            61 => {
                effect.start(EffectOperation::Mesh(clip(MAGIC, FRAME, circle())))?;
                effect.start(EffectOperation::Camera(CameraRecipe {
                    ticks: 74,
                    samples: Cow::Owned(
                        (14..88u32)
                            .map(|age| {
                                // Native scene offset Y 35 on ages 14..=21 and 70 on
                                // 22..=87, on odd ages only, becomes Bevy camera Y * 0.01.
                                let amplitude = if age < 22 { 0.35 } else { 0.7 };
                                let offset = Vec3::Y * amplitude * (age & 1) as f32;
                                CameraOffset {
                                    eye: offset,
                                    focus: offset,
                                    turn: Quat::IDENTITY,
                                }
                            })
                            .collect(),
                    ),
                }))?;
            }
            177 => {
                let (center, scale) = (LIGHT_CENTER, LIGHT_SCALE);
                let samples = light(STOP - 177);
                // The light fades in additively over 12 ticks; age 189 starts the opaque
                // copy. Fade `0x1000 - age * 0x155` scales the additive color toward black.
                let fading = samples
                    .iter()
                    .take(LIGHT_FADE_TICKS as usize)
                    .enumerate()
                    .map(|(age, sample)| MeshSample {
                        display_mix: Vec4::new(
                            0.0,
                            0.0,
                            0.0,
                            Q12(0x1000 - age as i32 * 0x155).to_f32(),
                        ),
                        ..sample.clone()
                    })
                    .collect();
                effect.start(EffectOperation::Mesh(clip(LIGHT_1_FADE, FRAME, fading)))?;
                effect.start(EffectOperation::Mesh(clip(ROPE, FRAME, samples)))?;
                // The flames sit at native (0, 10, ±880) and (±880, 10, 0) in the light's frame.
                for offset in [
                    Vec3::new(0.0, -0.1, -8.8),
                    Vec3::new(0.0, -0.1, 8.8),
                    Vec3::new(8.8, -0.1, 0.0),
                    Vec3::new(-8.8, -0.1, 0.0),
                ] {
                    effect.start(EffectOperation::ParticleBurst(flame(
                        EffectAnchor::frame(FRAME_SLOT, center + offset * scale),
                        age,
                    )))?;
                }
            }
            LIGHT_SOLID_AGE => {
                effect.start(EffectOperation::Mesh(clip(
                    LIGHT_1,
                    FRAME,
                    light(STOP - LIGHT_SOLID_AGE),
                )))?;
            }
            178 => {
                for sound in [663, 664, 665] {
                    effect.start(EffectOperation::Sound {
                        voice: SoundVoice::Group,
                        recipe: SoundRecipe::center(sound),
                    })?;
                }
            }
            231 => effect.start(EffectOperation::Model(ModelRecipe {
                asset: ModelAssetId(0),
                slot: ModelSlot(0),
                ticks: (STOP - 231) as u16,
                // Native (0, -440, center Z ± 875) lies 875 units toward the source in frame axes.
                anchor: EffectAnchor::frame(FRAME_SLOT, Vec3::new(0.0, 4.4, -8.75)),
                // The model keeps the frame's facing; native auxiliary scale 0xe00 converts to 0.875.
                transform: Transform::from_scale(Vec3::splat(0.875)),
                ..ModelRecipe::DEFAULT
            }))?,
            276 => {
                for sound in [666, 667, 668] {
                    effect.start(EffectOperation::Sound {
                        voice: SoundVoice::Group,
                        recipe: SoundRecipe::center(sound),
                    })?;
                }
            }
            348 => {
                for sound in [669, 670, 671] {
                    effect.start(EffectOperation::Sound {
                        voice: SoundVoice::Group,
                        recipe: SoundRecipe::center(sound),
                    })?;
                }
            }
            _ => {}
        }
        // The burst emitter starts at age 205 and births strips on its frames 2..=18.
        if (BURST_START + 2..=BURST_START + 18).contains(&age) {
            let local = age - BURST_START;
            self.bursts.retain(|last| *last >= age);
            for _ in 0..self.burst_rate.min(5) {
                if self.bursts.len() >= 31 {
                    break;
                }
                // The live strip count orders the yaw and selects the strip's slot.
                let live = self.bursts.len() as i32;
                let random = &mut context.random;
                let yaw = random.random_range(0..0x800) + 300 * live;
                let step = (random.random_range(0..370) + 130 + local as i32) / 2;
                let radius = random.random_range(0..1250) + 1550;
                let rise = -(random.random_range(0..250) + 250);
                let frames = random.random_range(4..8_u16);
                self.bursts.push(age + u32::from(frames) - 1);
                context
                    .branch(None, 0)
                    .start(EffectOperation::QuadTrail(QuadTrailRecipe::new(
                        vec![FRAME],
                        1,
                        frames,
                        Arc::new(BurstStrip {
                            yaw,
                            step,
                            radius,
                            rise,
                            frames,
                        }),
                    )))?;
            }
            if local.is_multiple_of(3) {
                self.burst_rate += 1;
            }
        }
        let mut effect = context.branch(None, 0);
        // Four flames light on the ring at native (0, -200, -2600) turned by their yaws.
        for (index, start) in [7, 13, 18, 22].into_iter().enumerate() {
            if age == start {
                let turn = [0x400, 0x800, 0xc00, 0][index] as f32;
                let position = yaw(turn) * Vec3::new(0.0, 2.0, 26.0);
                let mut body = effect.birth(index as u32);
                body.start(EffectOperation::ParticleBurst(flame(
                    EffectAnchor::frame(FRAME_SLOT, position),
                    age,
                )))?;
                let samples = (0..STOP - start).map(|_| MeshSample::scaled(2.0)).collect();
                // The light sits 50 units below the flame.
                body.start(EffectOperation::Mesh(MeshRecipe {
                    motion: Some(MeshMotion::Camera),
                    ..clip(
                        LIGHT_2,
                        EffectAnchor::frame(FRAME_SLOT, position + Vec3::new(0.0, 0.5, 0.0)),
                        samples,
                    )
                }))?;
            }
        }
        // Four columns rise at local 2, 10, 16 and 20 from main age 115.
        for (index, start) in [117, 125, 131, 135].into_iter().enumerate() {
            let (position, height, turn) = COLUMNS[index];
            if age == start {
                effect.start(EffectOperation::Mesh(clip(
                    STONE,
                    FRAME,
                    column(position, height, turn, (STOP - start) as usize),
                )))?;
            }
        }
        // Erupt meshes start on every sixth tick from main age 347 until the stop flag.
        if (347..STOP).contains(&age) && (age - 347).is_multiple_of(6) {
            let samples = (0..15)
                .map(|age| {
                    // Y scale starts at 0x400 and grows by a damped 0x400 velocity.
                    let height = 0.25 + 0.25 * (1.0 - 0.875f32.powi(age)) / 0.125;
                    // Request control 0x80 falls by 21 per tick after age 7.
                    let control = 0x80 - 21 * (age - 7).max(0);
                    MeshSample {
                        display_mix: color::keep(color::modulation(control)),
                        ..pose(Vec3::ZERO, Quat::IDENTITY, Vec3::new(1.0, height, 1.0), 1.0)
                    }
                })
                .collect();
            effect
                .birth((age - 347) / 6)
                .start(EffectOperation::Mesh(clip(ERUPT, FRAME, samples)))?;
        }
        // The ring wall worker starts at age 213 and first draws on its next frame.
        if age == 214 {
            effect.start(EffectOperation::Polygons(PolygonRecipe::new(
                // The rings sit on the lifted circle center, native Y -372.
                EffectAnchor::frame(FRAME_SLOT, Vec3::new(0.0, 3.72, 0.0)),
                ring_wall().into(),
            )))?;
        }
        let puffs = self.smoke(age, &mut context.random);
        let mut effect = context.branch(None, 0);
        for puff in puffs {
            if let Some(birth) = puff.birth() {
                effect.start(birth)?;
            }
        }
        if age == STOP {
            effect.start(EffectOperation::RemoveModel(ModelSlot(0)))?;
        }
        // Five curse meshes wrap each recipient, eleven ticks apart.
        for recipient in 0..context.recipients {
            let start = STOP + 2 + 2 * recipient as u32;
            let Some(local) = age.checked_sub(start) else {
                continue;
            };
            if local % 11 != 0 || local > 44 {
                continue;
            }
            let turn = context.random.random_range(0..4096) as f32;
            let spin = context.random.random_range(40..140) as f32;
            let samples = (0..29)
                .map(|age| {
                    // Scale 0xe14 grows by 180 per tick; colors cycle for 22 ticks, then fade over six.
                    let scale = (0xe14 as f32 + 180.0 * age as f32) / 4096.0;
                    let shade = 1.0 - (age as f32 - 22.0).max(0.0) / 6.0;
                    MeshSample {
                        display_mix: Vec4::new(0.0, 0.0, 0.0, 1.0 - shade),
                        ..pose(
                            Vec3::ZERO,
                            yaw(turn + spin * age as f32),
                            Vec3::splat(scale),
                            1.0,
                        )
                    }
                })
                .collect();
            context
                .branch(Some(recipient), local / 11)
                .start(EffectOperation::Mesh(clip(
                    CURSE,
                    EffectAnchor::recipient(PointSelection::Attachment(0)),
                    samples,
                )))?;
        }
        if age == 417 {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age >= 443))
    }
}
