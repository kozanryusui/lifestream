//! Defines Knights of the Round's sunken arena, thirteen knight strikes and closing.
//!
//! [`Knights`] sinks the arena below the recipients, darkens it, moves the
//! recipients to frame 0 and lets thirteen knight models pass the recipients in
//! sequence. Each knight draws its blade trails and strikes once; every strike
//! shows its impacts ([`strike`]) and its share of the results. Runtime
//! controllers own the models, meshes, sprites, points, trails, staged
//! recipients, capture, camera and arena fade.
//!
//! # Coordinate space
//!
//! Knights 1, 2, 4..=7 and 9..=12 move in the view space of a fixed eye and
//! focus pair, knights 3 and 8 in the view space of the live camera (native X
//! right, Y down, Z forward). [`place`] converts those points to frame-local or
//! camera-local Bevy axes. Knight 13 moves in native frame axes. Native
//! `(x, y, z)` converts to Bevy `(x, -y, -z)` at 0.01.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Captures frame 0; starts the 1114-tick camera program. |
//! | 15 | Sounds; shakes the camera; captures the arena below frame 0 and stages the recipients through 1113 ([`recipient`]). |
//! | 16..=54 | Sinks the receiver that carries the arena image; fragments of it fly up ([`opening`]). |
//! | 25 | Shows the turning `TUBE_1` mesh through 82; it scrolls from 55. |
//! | 54 | The camera narrows to focal length 256; it returns to 512 at 84. |
//! | 55 | Darkens the arena to black over 30 ticks; it stays black through 1039. |
//! | 84 | Hides the stage and the enemies outside the recipients through 1039. |
//! | 85..=894 | Draws the screen environment behind every model: scrolling tubes, `BG_1` tiles, streaks, turning spheres and the star burst pair. |
//! | 105 | Sounds for knight 1. |
//! | 115 | Starts knight 1; knights 2 through 13 start at 169, 228, 272, 336, 387, 429, 493, 536, 652, 718, 779 and 895. |
//! | 850 | Sounds. |
//! | 1039 | Hides the recipients through 1113. |
//! | 1040 | Clears the arena fade; breaks the closing geometry into 244 triangles over 75 ticks under an additive gray screen. |
//! | 1080 | Sounds. |
//! | 1130 | The owner retires; the party restoration guard of [`super::Summon`] continues. |
//!
//! While a knight fades in or out, each of its local ages in [`Knight::glints`]
//! starts two fade glints at its model origin of the previous age, moved by
//! native `-200..=199` per axis. A glint is a pair of camera-plane lines from
//! the center, raw gray 128, to black ends `ext` native units away, where
//! `ext = sin(age * 0x200) * 100` on its ages 0..=7. The glint starts at a
//! random roll and turns by `0x200..=0x5ff` after each draw.
//!
//! The closing triangles stand in frame 0 turned by native yaw `0x400` and
//! raised by native 2000 ([`Closing`]). Over closing ticks 0..30 each one
//! turns slightly and shrinks along its own Z axis in a five-tick window keyed
//! by its native height; from tick 30 it flies off along its normal, rising
//! and fading to black while its X axis keeps the shrunk scale. A
//! full-viewport additive gray of raw 128 draws over them and fades over the
//! last 45 ticks.
//!
//! Each knight follows its phase rules ([`phase`]): position, facing, Q12
//! scale and a fade toward white, with the draw of each local age using the
//! preceding update. Knight 13 holds its motion frame over local ages 49..=66.
//!
//! # Party restoration
//!
//! [`super::Summon`] plays the summon start before age 0 and the party
//! restoration guard after the owner retires. Knights of the Round returns
//! from the original's summon start before the auxiliary actor setup, so its
//! owner starts the guard itself at main age 1130 instead of the summon
//! model's retirement. The auxiliary actor never runs, its ready flag stays
//! set and the guard does not delay the next action.
//!
//! Each knight's strike age is in [`ROSTER`]. A strike reveals the next
//! `recipients / 13` share of the results, so the last strike reveals the rest.
//!
//! # Differences
//!
//! - The screen environment starts from the executable's compiled tube and
//!   sphere angles and the zero streak accumulators and tile scroll on every
//!   cast; the game advances those writable records in place, so a later cast
//!   in the same session starts from the angles the previous cast left
//!   (state shared between casts).
//! - The arena fragments show the capture texels at `(94, 94)`: the original
//!   reads them from fields of the emitter that nothing writes, which hold the
//!   values of the slot's previous occupant (uninitialized values).
//! - Random jitter turns the hit sprites, the converging sprites and the
//!   fade-glint centers around fixed axes in a different order than the
//!   original (randomness details).
//! - In windows wider or taller than 4:3 the tubes that lie across the view, the turning spheres, the
//!   closing triangles and the closing gray zoom about the view center until
//!   they fill the visible area; the original only draws a 4:3 screen.

mod data;
mod opening;
mod phase;
mod screen;
mod strike;

use super::Summon;
use crate::native::world_vec;
use lifestream_battle::authoring::{color, BATTLE_SCALE};
use lifestream_fixed::{Angle, Q12Vec3, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::{euler_xyz, euler_yxz};
use lifestream_battle::authoring::{
    asset::{
        EffectAsset, LmdGeometry, LmdSource, MeshSource, ModelSource, QuadSource, SpriteFrames,
        SpriteSource, SpriteTextures, TextureSource,
    },
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        ActorGroup, ActorLease, ActorLeaseKind, ArenaFadeRecipe, ArenaTarget, CameraAttachment,
        CameraCommand, CameraMotion, CameraProgramSource, EffectAnchor, EffectOperation,
        FragmentFace, FragmentFade, FragmentPath, FragmentPose, FragmentRecipe, FragmentSnapshot,
        FrameRecipe, LinePath, LineRecipe, LineSegment, LineSpace, LineVertex, MeshAnimation,
        MeshAssetId, MeshMotion, MeshRecipe, MeshSample, ModelAssetId, ModelGroups, ModelHide,
        ModelRecipe, ModelShade, ModelSlot, OverlayRamp, PointSelection, ResultSlot, ScalarCurve,
        ScreenOrigin, ShakeRecipe, SoundRecipe, SoundVoice, SpriteAssetId, StageCenter,
        StageCoincident, StageFollow, StageHinge, StageLevel, StageOrigin, StagePhase, StageRecipe,
        StageSelection, StageShadow, TrailProfile, TrailRecipe, TrailSource,
    },
    schema::{EffectScript, EffectScriptEntry},
    table::ColoredFace,
    PointPose,
};
use lifestream_render::model::ModelDepth;

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::battle::{CameraLane, CameraWordEasing};
use rand::{rngs::SmallRng, RngExt};
use std::{borrow::Cow, iter, num::NonZeroU8, sync::Arc};

/// Declares Knights of the Round's action entry, framed between the invocation and the source actor.
pub(crate) static KNIGHTS: EffectScript = EffectScript {
    name: "knights",
    assets: Knights::ASSETS,
    entries: &EffectScriptEntry::start(&Summon::new(Knights {
        revealed: 0,
        streaks: screen::Streaks::NEW,
    })),
};

/// Plays Knights of the Round's dark arena, thirteen knight strikes and closing.
///
/// Frame 0 projects the invocation position onto the world Z axis and faces
/// along the signed world Z direction toward source actor 0. Every placement uses
/// that frame.
#[derive(Clone)]
pub(crate) struct Knights {
    /// Invocation-owned count of result slots revealed so far.
    pub revealed: usize,
    /// Invocation-owned birth accumulators of the screen streak emitters.
    streaks: screen::Streaks,
}

/// Identifies the `HIT1` strike flash.
const HIT1: MeshAssetId = MeshAssetId(0);
/// Identifies the `HIT2` strike flash.
const HIT2: MeshAssetId = MeshAssetId(1);
/// Identifies the `HIT3` strike flash.
const HIT3: MeshAssetId = MeshAssetId(2);
/// Identifies the strike ring.
const RING1: MeshAssetId = MeshAssetId(3);
/// Identifies the explosion shell of knight 3.
const EXP_1: MeshAssetId = MeshAssetId(4);
/// Identifies the light disc of knights 7 and 9.
const CIRCLE_1: MeshAssetId = MeshAssetId(5);
/// Identifies the ice shell of knight 7.
const ICE_1: MeshAssetId = MeshAssetId(6);
/// Identifies the opening tube.
const TUBE_1: MeshAssetId = MeshAssetId(7);
/// Identifies the closing breakup geometry.
const CLOSING: MeshAssetId = MeshAssetId(8);
/// Identifies the closing screen gray.
const CLOSING_GRAY: MeshAssetId = MeshAssetId(9);
/// Identifies the light disc that draws over every model, for knight 13's pair.
const CIRCLE_1_FRONT: MeshAssetId = MeshAssetId(16);
/// Identifies the alpha-blended ice shell of knight 7.
const ICE_1_SOLID: MeshAssetId = MeshAssetId(17);
/// Identifies the rock of knight 9.
const METEO_A: MeshAssetId = MeshAssetId(18);
/// Identifies the opening tube with mirrored texture V.
const TUBE_1_MIRROR: MeshAssetId = MeshAssetId(19);
/// Identifies the hit sprite bank.
const HIT_1: SpriteAssetId = SpriteAssetId(0);
/// Identifies the burst sprite bank of knight 3.
const BOMB_A: SpriteAssetId = SpriteAssetId(1);

/// Defines the closing age.
const CLOSING_AGE: u32 = 1040;
/// Defines the owner's retirement age, main frame `0x46a`, on which the party restoration guard starts.
const OWNER_END: u32 = 1130;
/// Defines the closing breakup's drawn ticks.
const CLOSING_TICKS: u16 = 75;

/// Declares a mesh source at descriptor multiplier 200 (parameter `0xc8`) with battle textures.
const fn mesh_source(asset: MeshAssetId, descriptor: &'static str, cull: bool) -> MeshSource {
    MeshSource {
        scale: 200.0,
        texture_directory: Some("ff7/data/battle"),
        cull,
        ..MeshSource::new(asset.0, descriptor, MeshBlend::Fixed(EffectBlend::Additive))
    }
}

/// Declares an additive mesh at descriptor multiplier 200 (parameter `0xc8`).
const fn mesh(asset: MeshAssetId, descriptor: &'static str, cull: bool) -> EffectAsset {
    EffectAsset::Mesh(mesh_source(asset, descriptor, cull))
}

/// Declares a knight package.
const fn knight(index: usize, prefix: &'static str) -> EffectAsset {
    EffectAsset::Model(ModelSource {
        asset: ModelAssetId(index),
        prefix,
    })
}

impl Knights {
    /// Declares the thirteen knight packages and the effect meshes.
    pub(crate) const ASSETS: &'static [EffectAsset] = &[
        knight(0, "ff7/data/battle/knight01"),
        knight(1, "ff7/data/battle/knight02"),
        knight(2, "ff7/data/battle/knight03"),
        knight(3, "ff7/data/battle/knight04"),
        knight(4, "ff7/data/battle/knight05"),
        knight(5, "ff7/data/battle/knight06"),
        knight(6, "ff7/data/battle/knight07"),
        knight(7, "ff7/data/battle/knight08"),
        knight(8, "ff7/data/battle/knight09"),
        knight(9, "ff7/data/battle/knight10"),
        knight(10, "ff7/data/battle/knight11"),
        knight(11, "ff7/data/battle/knight12"),
        knight(12, "ff7/data/battle/knight13"),
        mesh(HIT1, "ff7/data/battle/hit1.rsd", false),
        mesh(HIT2, "ff7/data/battle/hit2.rsd", false),
        mesh(HIT3, "ff7/data/battle/hit3.rsd", false),
        mesh(RING1, "ff7/data/battle/ring1.rsd", true),
        EffectAsset::Mesh(MeshSource {
            scale: 200.0,
            ..MeshSource::new(
                EXP_1.0,
                "ff7/data/battle/summon/knights/exp_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        mesh(
            CIRCLE_1,
            "ff7/data/battle/summon/knights/circle_1.rsd",
            false,
        ),
        // Raw depth zero draws knight 13's pair over every model.
        EffectAsset::Mesh(MeshSource {
            depth: ModelDepth::Overlay,
            ..mesh_source(
                CIRCLE_1_FRONT,
                "ff7/data/battle/summon/knights/circle_1.rsd",
                false,
            )
        }),
        mesh(ICE_1, "ff7/data/battle/summon/knights/ice_1.rsd", true),
        // The descriptor draws the mesh opaque.
        EffectAsset::Mesh(MeshSource {
            blend: MeshBlend::Fixed(EffectBlend::Opaque),
            ..mesh_source(
                ICE_1_SOLID,
                "ff7/data/battle/summon/knights/ice_1.rsd",
                true,
            )
        }),
        EffectAsset::Mesh(MeshSource {
            blend: MeshBlend::Fixed(EffectBlend::Opaque),
            texture_directory: Some("ff7/data/battle/summon/knights"),
            ..mesh_source(METEO_A, "ff7/data/battle/meteo_a.rsd", true)
        }),
        mesh(TUBE_1, "ff7/data/battle/tube_1.rsd", false),
        EffectAsset::Mesh(MeshSource {
            mirror: Some(screen::MIRROR_PIVOT),
            ..mesh_source(TUBE_1_MIRROR, "ff7/data/battle/tube_1.rsd", false)
        }),
        EffectAsset::Radial(opening::RECEIVER_SOURCE),
        EffectAsset::Radial(opening::RECEIVER_EDGE_SOURCE),
        EffectAsset::Sprite(SpriteSource {
            palette: strike::HIT_1_PALETTE,
            ..SpriteSource::new(
                HIT_1.0,
                "ff7/data/battle/summon/knights/hit_1.s",
                SpriteTextures::Single("ff7/data/battle/summon/knights/hit_1.tex"),
                SpriteFrames::Range { start: 0, end: 8 },
                EffectBlend::Additive,
            )
        }),
        EffectAsset::Sprite(SpriteSource {
            palette: strike::BOMB_A_PALETTE,
            ..SpriteSource::new(
                BOMB_A.0,
                "ff7/data/battle/summon/knights/bomb_a.s",
                SpriteTextures::Single("ff7/data/battle/summon/knights/bomb_a.tex"),
                SpriteFrames::Range { start: 0, end: 16 },
                EffectBlend::Additive,
            )
        }),
        // Packet command 0x22 draws flat semitransparent triangles, which add.
        EffectAsset::Lmd(LmdSource {
            asset: CLOSING,
            mesh: LmdGeometry::Table(&data::CLOSING),
            uv_size: None,
            held_quads: 0,
            texture: None,
            shape: None,
            scale: 1.0,
            blend: EffectBlend::Additive,
            depth: ModelDepth::Automatic,
            palette: 0,
        }),
        // The gray covers the scene viewport, rows 0..166. No scene shows below
        // those rows, so the quad covers the 320 by 240 view.
        EffectAsset::Quad(QuadSource {
            asset: CLOSING_GRAY,
            size: Vec2::new(320.0, 240.0),
            uv: Rect {
                min: Vec2::ZERO,
                max: Vec2::ONE,
            },
            cells: UVec2::ONE,
            wave: None,
            blend: EffectBlend::Additive,
            depth: ModelDepth::Overlay,
        }),
        mesh(screen::CYLINDER, "ff7/data/battle/cylinder.rsd", true),
        EffectAsset::Mesh(MeshSource {
            mirror: Some(screen::MIRROR_PIVOT),
            scale: 200.0,
            texture_directory: Some("ff7/data/battle"),
            ..MeshSource::new(
                screen::CYLINDER_MIRROR.0,
                "ff7/data/battle/cylinder.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        mesh(screen::SPHERE_1, "ff7/data/battle/sphere_1.rsd", true),
        // `COSMO_1` lies beside the summon's descriptors.
        EffectAsset::Mesh(MeshSource {
            scale: 200.0,
            texture_directory: Some("ff7/data/battle/summon/knights"),
            ..MeshSource::new(
                screen::SPHERE_3.0,
                "ff7/data/battle/sphere_3.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        mesh(
            screen::SENKOU,
            "ff7/data/battle/summon/knights/senkou.rsd",
            true,
        ),
        mesh(
            screen::BEAM_1,
            "ff7/data/battle/summon/knights/beam_1.rsd",
            false,
        ),
        EffectAsset::Texture(TextureSource {
            asset: screen::BG_1,
            texture: "ff7/data/battle/bg_1.tex",
            palette: 0,
        }),
    ];
}

/// Defines frame 0's origin.
const FRAME: EffectAnchor = EffectAnchor::frame(0, Vec3::ZERO);

/// Selects the coordinate space of a knight path.
enum View {
    /// Uses the view space of a native frame-axis eye looking at a native focus.
    LookAt {
        /// Native frame-axis eye position.
        eye: Vec3,
        /// Native frame-axis focus position.
        focus: Vec3,
    },
    /// Uses native frame axes.
    Frame,
    /// Uses the view space of the live camera.
    Camera,
}

/// Describes a knight's strike at the recipients.
struct Blow {
    /// Impact descriptors drawn at every recipient.
    impacts: &'static [strike::Descriptor],
    /// Starts three hit sprites at every recipient.
    sprites: bool,
    /// Starts the white flash: a one-frame rise and a seven-frame reverse.
    flash: bool,
}

impl Blow {
    /// Leaves the strike to the knight's impact child.
    const CHILD: Self = Self {
        impacts: &[],
        sprites: false,
        flash: false,
    };
}

/// Describes a knight's schedule, path space, trails and strike.
struct Knight {
    /// Effect age at which the knight starts.
    start: u32,
    /// Local lifetime in battle frames.
    life: u32,
    /// Local age of the strike.
    strike: u32,
    /// Model point that carries the blade trails.
    point: usize,
    /// Native local Z of the trail edges along the model point's axis, one pair per trail.
    trails: &'static [(f32, f32)],
    /// Local age at which the trails start.
    trail_start: u32,
    /// Inclusive local age ranges that start fade glints while the model fades in or out.
    glints: &'static [(u32, u32)],
    /// Coordinate space of the path.
    view: View,
    /// Strike at the recipients on the strike age.
    blow: Blow,
    /// Sound effect id and the main age that plays it.
    ///
    /// The sound of knight 1 plays at 105, ten ticks before the knight starts:
    /// main age 85 schedules it with delay 20.
    sound: (u16, u32),
}

/// Lists the thirteen knights in start order.
///
/// Eye and focus pairs come from the compiled look-at table; knights 3 and 8
/// move in the view space of the live camera, and knight 13 uses frame axes. Model points are the compiled ids `33, 47, 30, 43, 33, 43, 30,
/// 47, 30, 47, 43, 33, 48`.
const ROSTER: [Knight; 13] = [
    Knight {
        start: 115,
        life: 86,
        strike: 50,
        point: 33,
        trails: &[(-2000.0, 0.0)],
        trail_start: 1,
        glints: &[(1, 30), (58, 86)],
        view: View::LookAt {
            eye: Vec3::new(-11000.0, -3000.0, -2000.0),
            focus: Vec3::ZERO,
        },
        blow: Blow {
            impacts: &strike::KNIGHT_1,
            sprites: true,
            flash: true,
        },
        sound: (692, 105),
    },
    Knight {
        start: 169,
        life: 72,
        strike: 50,
        point: 47,
        trails: &[(-2554.0, 0.0), (0.0, 2180.0)],
        trail_start: 1,
        glints: &[(1, 40), (58, 72)],
        view: View::LookAt {
            eye: Vec3::new(6000.0, 8000.0, -6000.0),
            focus: Vec3::new(0.0, 1000.0, 0.0),
        },
        blow: Blow {
            impacts: &strike::KNIGHT_2,
            sprites: true,
            flash: true,
        },
        sound: (694, 189),
    },
    Knight {
        start: 228,
        life: 68,
        strike: 46,
        point: 30,
        trails: &[(-1476.0, 0.0), (0.0, 1517.0)],
        trail_start: 1,
        glints: &[(1, 15), (45, 68)],
        view: View::Camera,
        blow: Blow::CHILD,
        sound: (696, 233),
    },
    Knight {
        start: 272,
        life: 84,
        strike: 52,
        point: 43,
        trails: &[(-2129.0, 0.0)],
        trail_start: 1,
        glints: &[(1, 24)],
        view: View::LookAt {
            eye: Vec3::new(12000.0, -5500.0, -1900.0),
            focus: Vec3::new(0.0, 500.0, 1100.0),
        },
        blow: Blow {
            impacts: &strike::KNIGHT_4,
            sprites: true,
            flash: true,
        },
        sound: (698, 307),
    },
    Knight {
        start: 336,
        life: 56,
        strike: 35,
        point: 33,
        trails: &[(-2709.0, 0.0)],
        trail_start: 1,
        glints: &[(1, 15), (43, 56)],
        view: View::LookAt {
            eye: Vec3::new(-2000.0, 0.0, -10000.0),
            focus: Vec3::new(-2000.0, 0.0, 0.0),
        },
        blow: Blow {
            impacts: &strike::KNIGHT_5,
            sprites: true,
            flash: true,
        },
        sound: (700, 336),
    },
    Knight {
        start: 387,
        life: 48,
        strike: 14,
        point: 43,
        trails: &[(-2007.0, 0.0)],
        trail_start: 1,
        glints: &[(36, 48)],
        view: View::LookAt {
            eye: Vec3::new(-5000.0, 5000.0, 10000.0),
            focus: Vec3::ZERO,
        },
        blow: Blow {
            impacts: &strike::KNIGHT_6,
            sprites: true,
            flash: true,
        },
        sound: (702, 387),
    },
    Knight {
        start: 429,
        life: 71,
        strike: 50,
        point: 30,
        trails: &[(-591.0, 0.0), (0.0, 567.0)],
        trail_start: 1,
        glints: &[(1, 15), (48, 71)],
        view: View::LookAt {
            eye: Vec3::new(-5000.0, -15000.0, 10000.0),
            focus: Vec3::ZERO,
        },
        blow: Blow::CHILD,
        sound: (724, 429),
    },
    Knight {
        start: 493,
        life: 51,
        strike: 26,
        point: 47,
        trails: &[(-2376.0, 0.0), (0.0, 2296.0)],
        trail_start: 5,
        glints: &[(1, 12), (39, 51)],
        view: View::Camera,
        blow: Blow {
            impacts: &strike::KNIGHT_8,
            sprites: true,
            flash: true,
        },
        sound: (706, 503),
    },
    Knight {
        start: 536,
        life: 95,
        strike: 101,
        point: 30,
        trails: &[(-1401.0, 0.0), (0.0, 1426.0)],
        trail_start: 1,
        glints: &[(1, 40)],
        view: View::LookAt {
            eye: Vec3::new(0.0, -20000.0, 1000.0),
            focus: Vec3::ZERO,
        },
        blow: Blow::CHILD,
        sound: (708, 536),
    },
    Knight {
        start: 652,
        life: 76,
        strike: 51,
        point: 47,
        trails: &[(-2270.0, 0.0), (0.0, 2364.0)],
        trail_start: 1,
        glints: &[(1, 25), (63, 76)],
        view: View::LookAt {
            eye: Vec3::new(0.0, -10000.0, 1000.0),
            focus: Vec3::ZERO,
        },
        blow: Blow {
            impacts: &strike::KNIGHT_10,
            sprites: true,
            flash: true,
        },
        sound: (710, 667),
    },
    Knight {
        start: 718,
        life: 72,
        strike: 56,
        point: 43,
        trails: &[(-1952.0, 0.0)],
        trail_start: 1,
        glints: &[(1, 18), (58, 72)],
        view: View::LookAt {
            eye: Vec3::new(0.0, 0.0, 10000.0),
            focus: Vec3::ZERO,
        },
        blow: Blow {
            impacts: &strike::KNIGHT_11,
            sprites: true,
            flash: true,
        },
        sound: (712, 738),
    },
    Knight {
        start: 779,
        life: 71,
        strike: 56,
        point: 33,
        trails: &[(-1818.0, 0.0)],
        trail_start: 1,
        glints: &[(1, 30)],
        view: View::LookAt {
            eye: Vec3::new(0.0, -10000.0, 12000.0),
            focus: Vec3::new(0.0, -2000.0, 2000.0),
        },
        blow: Blow {
            impacts: &strike::KNIGHT_12,
            sprites: true,
            flash: true,
        },
        sound: (714, 809),
    },
    Knight {
        start: 895,
        life: 120,
        strike: 112,
        point: 48,
        trails: &[(-6160.0, 0.0)],
        trail_start: 1,
        glints: &[(1, 48)],
        view: View::Frame,
        blow: Blow {
            impacts: &strike::KNIGHT_13,
            sprites: true,
            flash: false,
        },
        sound: (719, 900),
    },
];

/// Returns the frame-local Bevy transform of a view that converts `view` space to frame axes.
///
/// Native `(x, y, z)` converts to Bevy `(x, -y, -z)` at 0.01 in both the view
/// and the frame, so view-space forward becomes the Bevy view's -Z. The native
/// look-at basis uses world up `(0, -0x1000, 0)`, Bevy +Y. The live camera's
/// view returns identity: its positions stay camera-local.
fn view_transform(view: &View) -> Transform {
    match view {
        View::LookAt { eye, focus } => {
            Transform::from_translation(world_vec(*eye)).looking_at(world_vec(*focus), Vec3::Y)
        }
        View::Frame | View::Camera => Transform::IDENTITY,
    }
}

/// Converts a native view-space point of `view` to frame-local Bevy axes, or camera-local axes for the live camera.
fn place(view: &View, point: Vec3) -> Vec3 {
    view_transform(view).transform_point(world_vec(point))
}

/// Builds the two fade glints that knight `index` starts on local age `age`.
///
/// Ages 0 and 4 of a glint have zero length and draw nothing. A knight in
/// the live camera's view centers its glints on the model's current placement,
/// which shows the update of age `age - 1` in world space.
fn fade_glints(random: &mut SmallRng, index: usize, age: u32) -> EffectOperation {
    let anchor = match &ROSTER[index].view {
        View::Camera => EffectAnchor::model(index, PointSelection::Placement),
        _ => EffectAnchor::frame(0, position(index, age.saturating_sub(1))),
    };
    let segments = (0..2)
        .flat_map(|_| {
            // Native jitter (x, y, z) converts to frame-local Bevy (x, -y, -z) * 0.01.
            let mut jitter = || (random.random_range(0..400) - 200) as f32 * BATTLE_SCALE;
            let offset = Vec3::new(jitter(), -jitter(), -jitter());
            let mut roll = random.random_range(0..0x1000);
            let ends = (0..8)
                .map(|age: i32| {
                    let ext = Q12(Q12::from_f32_trunc(
                        (age as f32 * 0x200 as f32 * Angle::RADIANS_PER_UNIT).sin(),
                    )
                    .0)
                    .mul(100);
                    let angle = Angle(roll).radians();
                    // Native view offset (ext sin r, -ext cos r) has Y down; camera-plane Y is up.
                    let end = Vec3::new(angle.sin(), angle.cos(), 0.0) * ext as f32 * BATTLE_SCALE;
                    roll += random.random_range(0..0x400) + 0x200;
                    end
                })
                .collect::<Vec<_>>();
            [1usize, 5]
                .into_iter()
                .flat_map(move |first| {
                    let ends = ends.clone();
                    [1.0, -1.0].map(move |side| {
                        let frames: Arc<[[LineVertex; 2]]> = ends
                            .get(first..first + 3)
                            .unwrap_or(&[])
                            .iter()
                            .map(|end| {
                                [
                                    LineVertex {
                                        position: offset,
                                        color: Vec3::splat(color::flat(128)),
                                    },
                                    LineVertex {
                                        position: offset + *end * side,
                                        color: Vec3::ZERO,
                                    },
                                ]
                            })
                            .collect();
                        LineSegment {
                            delay: first as u16,
                            path: LinePath::Samples(frames),
                        }
                    })
                })
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    EffectOperation::Lines(LineRecipe {
        space: LineSpace::Facing {
            anchor,
            follow: false,
        },
        ..LineRecipe::new(EffectAnchor::INVOCATION, segments.into())
    })
}

/// Returns knight `index`'s frame-local Bevy position after phase update `update`.
fn position(index: usize, update: u32) -> Vec3 {
    let knight = &ROSTER[index];
    let point = phase::states(index, update + 1)
        .last()
        .map_or(Vec3::ZERO, |state| state.position.as_vec3());
    place(&knight.view, point)
}

/// Builds knight `index`'s model from its phase states.
///
/// The draw at local age `a` uses the state of update `a - 1`, so local age 0
/// stays hidden and the model lives through the retiring age `life`. The
/// pose turns the view-space rotation into frame axes; the uniform scale is
/// the Q12 phase scale. Knights in the live camera's view follow the camera
/// with camera-local poses. The color request mixes the body toward white by
/// `1 - (255 - min(fade >> 4, 255)) / 255`. Knight 13 holds its motion frame
/// over phase updates 48..=65, which the draws of local ages 49..=66 show.
fn model(index: usize) -> ModelRecipe {
    let knight = &ROSTER[index];
    let view = view_transform(&knight.view);
    let states = phase::states(index, knight.life);
    let poses = iter::once(states.first())
        .chain(states.iter().map(Some))
        .flatten()
        .map(|state| Transform {
            translation: place(&knight.view, state.position.as_vec3()),
            rotation: view.rotation * state.rotation(),
            scale: Vec3::splat(Q12(state.scale).to_f32()),
        })
        .collect::<Vec<_>>();
    let shades = iter::once(states.first())
        .chain(states.iter().map(Some))
        .flatten()
        .map(|state| ModelShade {
            tint: Vec3::ONE.extend(1.0 - color::inverse_level(state.fade)),
            additive: false,
        })
        .collect::<Vec<_>>();
    ModelRecipe {
        asset: ModelAssetId(index),
        slot: ModelSlot(index),
        ticks: (knight.life + 1) as u16,
        anchor: FRAME,
        poses: Cow::Owned(poses),
        shades: Cow::Owned(shades),
        hidden: Cow::Borrowed(&[ModelHide {
            ages: 0..1,
            groups: ModelGroups::All,
        }]),
        frozen: if index == 12 {
            Cow::Borrowed(&[49..67])
        } else {
            Cow::Borrowed(&[])
        },
        view: matches!(knight.view, View::Camera),
        ..ModelRecipe::DEFAULT
    }
}

/// Builds a blade trail between two native local Z offsets on knight `index`'s model point.
///
/// Joint frames use Bevy-converted axes, so native local Z converts to Bevy
/// local `-Z * 0.01`. Colors run from the compiled `(128, 192, 255)` at the
/// old edge toward black at the newest edge over eight sections.
fn trail(index: usize, edges: (f32, f32), ticks: u16) -> TrailRecipe {
    let point = PointSelection::Index(ROSTER[index].point);
    let mut recipe = TrailRecipe::new(
        ticks,
        3,
        TrailSource::Edges {
            left: EffectAnchor::model_local(
                index,
                point.clone(),
                Vec3::NEG_Z * edges.0 * BATTLE_SCALE,
            ),
            right: EffectAnchor::model_local(index, point, Vec3::NEG_Z * edges.1 * BATTLE_SCALE),
        },
    );
    recipe.subdivision = 8;
    recipe.profile = TrailProfile {
        width: Vec2::ONE,
        tail: Vec4::new(0.5, 0.75, 1.0, 1.0),
        head: Vec4::new(0.0, 0.0, 0.0, 1.0),
    };
    recipe
}

/// Returns the arena darkening weight at an effect age.
///
/// Native stage fade `0x1000` over 30 updates from 55 darkens the arena to
/// black; the reset at 1040 clears it.
fn darkness(age: u32) -> f32 {
    match age {
        0..55 => 0.0,
        55..85 => (age - 54) as f32 / 30.0,
        85..1040 => 1.0,
        _ => 0.0,
    }
}

/// Returns the overlay ramp duration for a nonzero tick count.
fn ramp(updates: u8) -> Result<NonZeroU8> {
    NonZeroU8::new(updates).context("overlay ramp duration is zero")
}

/// Defines the recipient lift's local age that hides the recipients and ends the bob.
const SUNK_AGE: u32 = 1024;

/// Defines the recipient lift's length: the pose restores at local age 1099, main age 1114.
const LIFT_TICKS: u32 = 1099;

/// Builds a recipient's sink, fall and float from main age 15 through 1113.
///
/// `distance` is the recipient's native horizontal distance from frame 0's
/// origin. Over local ages 0..39 native Y follows the sunken receiver at
/// that distance ([`opening::sink`]). Over 39..69 Y grows by a velocity that
/// starts at zero and grows by 50 per tick, and Y stays at most 25000. At
/// 69 the recipient jumps back up without interpolation; from then on the root
/// sits below the ground by the first attachment's height above
/// the root, so that point is at ground height, and bobs by native
/// `sin(phase + (age - 69) * 0x80) * 50` through local age 1023; from 1024 it
/// holds without the bob. The shadow lies on the sinking surface over local
/// ages 0..39 and is hidden afterwards. The float height is measured from world zero, so
/// raised enemies sink by their raise as well. Native +Y converts to a Bevy
/// slide along -Y at 0.01. The enemies at the recipient's X/Z position
/// receive its poses.
fn recipient(phase: f32, distance: i32) -> StageRecipe {
    let mut fall = opening::sink(38, distance);
    let mut velocity = 0;
    let phases = (0..LIFT_TICKS)
        .map(|age| {
            let constant = |start| ScalarCurve {
                start,
                linear: 0.0,
                quadratic: 0.0,
            };
            match age {
                0..69 => {
                    let lift = if age < 39 {
                        opening::sink(age, distance)
                    } else {
                        fall = (fall + velocity).min(25000);
                        velocity += 50;
                        fall
                    };
                    // While the recipient sinks with the ground its shadow lies on that
                    // surface; once it falls it has no shadow.
                    StagePhase {
                        slide: constant(-(lift as f32) * BATTLE_SCALE),
                        shadow: if age < 39 {
                            StageShadow::Surface
                        } else {
                            StageShadow::Hidden
                        },
                        ..StagePhase::HOLD
                    }
                }
                _ => {
                    let bob = if age < SUNK_AGE {
                        ((phase + (age - 69) as f32 * 128.0) * Angle::RADIANS_PER_UNIT).sin() * 0.5
                    } else {
                        0.0
                    };
                    StagePhase {
                        slide: constant(-bob),
                        // The root height is absolute: the center's height above the root, below world zero.
                        level: StageLevel {
                            placement: constant(-1.0),
                            ..StageLevel::ROOT
                        },
                        center: StageCenter::Attachment(0),
                        shadow: StageShadow::Hidden,
                        // The rise from the fall to the float is a jump.
                        cut: age == 69,
                        ..StagePhase::HOLD
                    }
                }
            }
        })
        .collect::<Vec<_>>();
    StageRecipe {
        selection: StageSelection::Recipient,
        coincident: StageCoincident::Seed,
        follow: StageFollow::Off,
        anchor: FRAME,
        origin: StageOrigin::Birth,
        rotation: Quat::IDENTITY,
        hinge: StageHinge {
            slide_axis: Vec3::Y,
            ..StageHinge::DEFAULT
        },
        phases: Cow::Owned(phases),
    }
}

/// Defines the camera program in frame-local Bevy axes, lasting 1114 ticks.
///
/// Native `(x, y, z)` becomes Bevy `(x, -y, -z)` at scale 0.01. The opening
/// four-tick yields keep the battle camera. The focal length is 256 over ticks
/// 54..83. The eye bends sideways over 365..370. Both lanes follow model point
/// 3 of knight 9 over 581..610, of knight 10 over 680..689 and of knight 12
/// over 814..823, and knight 13's translation over 944..959.
const CAMERA: CameraProgramSource = CameraProgramSource {
    anchor: FRAME,
    follow: false,
    ticks: 1115,
    commands: &[
        CameraCommand::focus(CameraMotion::Yield(4)),
        CameraCommand::eye(CameraMotion::Yield(4)),
        CameraCommand::focus(CameraMotion::Set(Vec3::ZERO)),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-100.0, 50.0, 50.0))),
        CameraCommand::focus(CameraMotion::Hold(50)),
        CameraCommand::eye(CameraMotion::Hold(50)),
        CameraCommand::Focal(256),
        CameraCommand::focus(CameraMotion::Set(Vec3::ZERO)),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(0.0, 200.0, 10.0))),
        CameraCommand::focus(CameraMotion::Interpolate {
            ticks: 30,
            target: Vec3::new(0.0, -50.0, 0.0),
            easing: CameraWordEasing::Shape(-511),
        }),
        CameraCommand::eye(CameraMotion::Interpolate {
            ticks: 30,
            target: Vec3::new(0.0, 0.0, 2.5),
            easing: CameraWordEasing::Shape(-511),
        }),
        CameraCommand::Focal(512),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, -50.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(0.0, -50.0, -100.0))),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 25,
            target: Vec3::ZERO,
        }),
        CameraCommand::eye(CameraMotion::Distance {
            ticks: 25,
            target: Vec3::new(-110.0, 30.0, 20.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(59)),
        CameraCommand::eye(CameraMotion::Hold(59)),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 32,
            target: Vec3::new(0.0, -10.0, 0.0),
        }),
        CameraCommand::eye(CameraMotion::Distance {
            ticks: 32,
            target: Vec3::new(60.0, -80.0, 60.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(32)),
        CameraCommand::eye(CameraMotion::Hold(32)),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 8,
            target: Vec3::new(10.0, 0.0, -5.0),
        }),
        CameraCommand::eye(CameraMotion::Distance {
            ticks: 8,
            target: Vec3::new(120.0, 150.0, 30.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(41)),
        CameraCommand::eye(CameraMotion::Hold(41)),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 14,
            target: Vec3::new(0.0, -10.0, -10.0),
        }),
        CameraCommand::eye(CameraMotion::Distance {
            ticks: 14,
            target: Vec3::new(120.0, 55.0, 19.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(10)),
        CameraCommand::eye(CameraMotion::Hold(10)),
        CameraCommand::focus(CameraMotion::Set(Vec3::ZERO)),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-100.0, -45.0, 20.0))),
        CameraCommand::focus(CameraMotion::Hold(40)),
        CameraCommand::eye(CameraMotion::Hold(40)),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 20,
            target: Vec3::ZERO,
        }),
        CameraCommand::eye(CameraMotion::Distance {
            ticks: 20,
            target: Vec3::new(-20.0, 0.0, 100.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(6)),
        // Native bend amplitude 0x400 is a quarter of the displacement.
        CameraCommand::eye(CameraMotion::Bend {
            ticks: 6,
            target: Vec3::new(-40.0, 0.0, -120.0),
            easing: CameraWordEasing::Shape(0),
            amplitude: 0.25,
        }),
        CameraCommand::focus(CameraMotion::Hold(15)),
        CameraCommand::eye(CameraMotion::Hold(15)),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 5,
            target: Vec3::ZERO,
        }),
        CameraCommand::eye(CameraMotion::Distance {
            ticks: 5,
            target: Vec3::new(-50.0, -50.0, -100.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(27)),
        CameraCommand::eye(CameraMotion::Hold(27)),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 16,
            target: Vec3::new(0.0, 0.0, -10.0),
        }),
        CameraCommand::eye(CameraMotion::Distance {
            ticks: 16,
            target: Vec3::new(-40.0, 150.0, -100.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(101)),
        CameraCommand::eye(CameraMotion::Hold(101)),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 8,
            target: Vec3::new(0.0, 0.0, -10.0),
        }),
        CameraCommand::eye(CameraMotion::Distance {
            ticks: 8,
            target: Vec3::new(30.0, 200.0, -50.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(38)),
        CameraCommand::eye(CameraMotion::Hold(38)),
        // Knight 9: focus at native (0, 700, 0), eye at (-5000, 700, 0) from model point 3.
        CameraCommand::Attach {
            lane: CameraLane::Focus,
            target: knight_point(8),
        },
        CameraCommand::Attach {
            lane: CameraLane::Eye,
            target: knight_point(8),
        },
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, -7.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-50.0, -7.0, 0.0))),
        CameraCommand::focus(CameraMotion::Hold(30)),
        CameraCommand::eye(CameraMotion::Hold(30)),
        CameraCommand::Detach(CameraLane::Focus),
        CameraCommand::Detach(CameraLane::Eye),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 0.0, -10.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(30.0, 200.0, -50.0))),
        CameraCommand::focus(CameraMotion::Hold(40)),
        CameraCommand::eye(CameraMotion::Hold(40)),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 29,
            target: Vec3::new(0.0, 10.0, -10.0),
        }),
        CameraCommand::eye(CameraMotion::Distance {
            ticks: 29,
            target: Vec3::new(-70.0, 100.0, -120.0),
        }),
        // Knight 10: focus at model point 3, eye at native (5000, 0, 0) from it.
        CameraCommand::Attach {
            lane: CameraLane::Focus,
            target: knight_point(9),
        },
        CameraCommand::Attach {
            lane: CameraLane::Eye,
            target: knight_point(9),
        },
        CameraCommand::focus(CameraMotion::Set(Vec3::ZERO)),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(50.0, 0.0, 0.0))),
        CameraCommand::focus(CameraMotion::Hold(10)),
        CameraCommand::eye(CameraMotion::Hold(10)),
        // Detaching keeps the attached positions as the start of the eased moves.
        CameraCommand::Detach(CameraLane::Focus),
        CameraCommand::Detach(CameraLane::Eye),
        CameraCommand::focus(CameraMotion::Interpolate {
            ticks: 37,
            target: Vec3::new(0.0, 0.0, -10.0),
            easing: CameraWordEasing::Shape(767),
        }),
        CameraCommand::eye(CameraMotion::Interpolate {
            ticks: 37,
            target: Vec3::new(0.0, 150.0, -30.0),
            easing: CameraWordEasing::Shape(767),
        }),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 10,
            target: Vec3::new(0.0, 10.0, 0.0),
        }),
        CameraCommand::eye(CameraMotion::Distance {
            ticks: 10,
            target: Vec3::new(0.0, 10.0, -50.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(10)),
        CameraCommand::eye(CameraMotion::Hold(10)),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 41,
            target: Vec3::ZERO,
        }),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 41,
            target: Vec3::new(0.0, -20.0, -100.0),
        }),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 11,
            target: Vec3::new(-5.0, 20.0, -20.0),
        }),
        CameraCommand::eye(CameraMotion::Distance {
            ticks: 11,
            target: Vec3::new(0.0, 100.0, -120.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(15)),
        CameraCommand::eye(CameraMotion::Hold(15)),
        // Knight 12: focus at model point 3, eye at native (5000, 0, 0) from it.
        CameraCommand::Attach {
            lane: CameraLane::Focus,
            target: knight_point(11),
        },
        CameraCommand::Attach {
            lane: CameraLane::Eye,
            target: knight_point(11),
        },
        CameraCommand::focus(CameraMotion::Set(Vec3::ZERO)),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(50.0, 0.0, 0.0))),
        CameraCommand::focus(CameraMotion::Hold(10)),
        CameraCommand::eye(CameraMotion::Hold(10)),
        CameraCommand::Detach(CameraLane::Focus),
        CameraCommand::Detach(CameraLane::Eye),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, -10.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(80.0, -80.0, 70.0))),
        CameraCommand::focus(CameraMotion::Hold(25)),
        CameraCommand::eye(CameraMotion::Hold(25)),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 45,
            target: Vec3::ZERO,
        }),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 45,
            target: Vec3::new(0.0, 200.0, -50.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(50)),
        CameraCommand::eye(CameraMotion::Hold(50)),
        // Knight 13: focus at native (0, -2200, 0) from the knight's translation;
        // the eye moves from (0, -2200, 1000) to (0, -2200, 5000).
        CameraCommand::Attach {
            lane: CameraLane::Focus,
            target: KNIGHT_13,
        },
        CameraCommand::Attach {
            lane: CameraLane::Eye,
            target: KNIGHT_13,
        },
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 22.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(0.0, 22.0, -10.0))),
        CameraCommand::focus(CameraMotion::Hold(16)),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 16,
            target: Vec3::new(0.0, 22.0, -50.0),
        }),
        CameraCommand::Detach(CameraLane::Focus),
        CameraCommand::Detach(CameraLane::Eye),
        CameraCommand::focus(CameraMotion::Interpolate {
            ticks: 54,
            target: Vec3::new(0.0, 25.0, 50.0),
            easing: CameraWordEasing::Shape(767),
        }),
        CameraCommand::eye(CameraMotion::Interpolate {
            ticks: 54,
            target: Vec3::new(0.0, -40.0, -150.0),
            easing: CameraWordEasing::Shape(767),
        }),
        CameraCommand::focus(CameraMotion::Hold(10)),
        CameraCommand::eye(CameraMotion::Hold(10)),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 10,
            target: Vec3::ZERO,
        }),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 10,
            target: Vec3::new(0.0, 5.0, -80.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(5)),
        CameraCommand::eye(CameraMotion::Hold(5)),
        CameraCommand::focus(CameraMotion::Interpolate {
            ticks: 30,
            target: Vec3::new(0.0, 25.0, 0.0),
            easing: CameraWordEasing::Shape(736),
        }),
        CameraCommand::eye(CameraMotion::Hold(30)),
        CameraCommand::focus(CameraMotion::Hold(45)),
        CameraCommand::eye(CameraMotion::Hold(45)),
        CameraCommand::End,
    ],
};

/// Selects knight `index`'s model point 3, which the camera lanes follow.
const fn knight_point(index: usize) -> CameraAttachment {
    CameraAttachment {
        model: ModelSlot(index),
        point: PointPose::Joint(3),
    }
}

/// Selects knight 13's translation, which the camera lanes follow over ticks 944..959.
const KNIGHT_13: CameraAttachment = CameraAttachment {
    model: ModelSlot(12),
    point: PointPose::Placement,
};

impl EffectBehavior for Knights {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 15 {
            // Each recipient group draws its bob phase; a recipient at an earlier
            // group's X/Z position moves with that group.
            let mut claimed: Vec<Vec2> = Vec::new();
            // Frame 0 stands at the invocation's world Z on the world Z axis.
            let center = Vec2::new(0.0, context.origin.z);
            for index in 0..context.recipients {
                let first = context
                    .outcomes
                    .get(index)
                    .is_some_and(|outcome| outcome.first);
                let placement = context
                    .recipient_points
                    .get(index)
                    .and_then(|point| point.as_ref())
                    .context("knights requires each recipient's placement")?
                    .placement
                    .xz();
                if !first || claimed.contains(&placement) {
                    continue;
                }
                claimed.push(placement);
                let phase = context.random.random_range(0..4096) as f32;
                // Bevy world units convert back to native units at 1 / 0.01.
                let distance = (placement.distance(center) / BATTLE_SCALE) as i32;
                context
                    .branch(Some(index), 0)
                    .start(EffectOperation::StageActors(recipient(phase, distance)))?;
            }
        }
        let recipients_count = context.recipients;
        let random = &mut context.random;
        let glints = ROSTER
            .iter()
            .enumerate()
            .filter_map(|(index, knight)| {
                let local = age.checked_sub(knight.start)?;
                knight
                    .glints
                    .iter()
                    .any(|(first, last)| (*first..=*last).contains(&local))
                    .then(|| fade_glints(random, index, local))
            })
            .collect::<Vec<_>>();
        let environment = screen::births(age, &mut self.streaks, random);
        // The capture of age 15 binds from age 16, so the fragments of the
        // emitter's age 0 skip their first draw and start with those of age 1.
        let fragments = match age {
            16 => [
                opening::fragments(0, 1, random),
                opening::fragments(1, 0, random),
            ]
            .concat(),
            17..55 => opening::fragments(age - 15, 0, random),
            _ => Vec::new(),
        };
        let children = ROSTER
            .iter()
            .enumerate()
            .filter_map(|(index, knight)| Some((index, age.checked_sub(knight.start)?)))
            .map(|(index, local)| children(index, local, random))
            .collect::<Result<Vec<_>>>()?
            .concat();
        {
            let mut effect = context.branch(None, 0);
            if (55..=1040).contains(&age) {
                effect.start(EffectOperation::ArenaFade {
                    recipe: ArenaFadeRecipe {
                        samples: Cow::Owned(vec![darkness(age)]),
                        color: Vec3::ZERO,
                    },
                    target: ArenaTarget::Mix,
                })?;
            }
            // Stage flags hide the stage over ages 84..1039.
            if age == 84 {
                effect.start(EffectOperation::hidden_stage(956))?;
            }
            let sound = match age {
                15 => Some(689),
                850 => Some(716),
                1080 => Some(728),
                _ => None,
            };
            if let Some(sound) = sound {
                effect.start(EffectOperation::Sound {
                    voice: SoundVoice::Group,
                    recipe: SoundRecipe::center(sound),
                })?;
            }
            if age == CLOSING_AGE {
                effect.start(EffectOperation::Fragments(closing()))?;
                effect.start(EffectOperation::Mesh(closing_gray()))?;
            }
            match age {
                0 => {
                    effect.start(EffectOperation::CaptureFrame(FrameRecipe::along_z(
                        0,
                        EffectAnchor::INVOCATION,
                        EffectAnchor::source(PointSelection::Index(0)),
                        0.0,
                    )))?;
                    effect.start(EffectOperation::WordCamera(CAMERA.load()?))?;
                }
                15 => {
                    // Native shake amplitude 50 holds for ten ticks and decays over 30.
                    effect.start(EffectOperation::Camera(
                        ShakeRecipe::linear(10, Vec3::Y, 0.5, 0.0).sample()?,
                    ))?;
                    effect.start(EffectOperation::CaptureImage(opening::capture()))?;
                }
                16 => {
                    for receiver in opening::receiver() {
                        effect.start(EffectOperation::Mesh(receiver))?;
                    }
                }
                25 => effect.start(EffectOperation::Camera(
                    ShakeRecipe::linear(30, Vec3::Y, 0.5, -0.5 / 30.0).sample()?,
                ))?,
                _ => {}
            }
            if let Some(local) = age.checked_sub(25) {
                for tube in opening::tube(local) {
                    effect.start(EffectOperation::Mesh(tube))?;
                }
            }
            for pool in fragments {
                effect.start(EffectOperation::Points(pool))?;
            }
            // The stage flags also hide the enemies outside the recipients through 1039.
            if age == 84 {
                effect.start(EffectOperation::LeaseActors {
                    kind: ActorLeaseKind::Hide,
                    lease: ActorLease {
                        selection: StageSelection::Outside(ActorGroup::Enemies),
                        coincident: StageCoincident::Own,
                        ticks: 1040 - 84,
                    },
                })?;
            }
            // The recipients hide when they stop bobbing, until their restoration at 1114.
            if age == 15 + SUNK_AGE {
                effect.start(EffectOperation::LeaseActors {
                    kind: ActorLeaseKind::Hide,
                    lease: ActorLease {
                        selection: StageSelection::Recipients,
                        coincident: StageCoincident::Own,
                        ticks: (LIFT_TICKS - SUNK_AGE) as u16,
                    },
                })?;
            }
            for recipe in environment {
                effect.start(EffectOperation::Mesh(recipe))?;
            }
            if let Some(layer) = screen::tile_layer(age) {
                effect.start(EffectOperation::ScreenLayer(layer))?;
            }
            effect.start_all(glints)?;
            effect.start_all(children)?;
            for (index, knight) in ROSTER.iter().enumerate() {
                if age == knight.sound.1 {
                    effect.start(EffectOperation::Sound {
                        voice: SoundVoice::Group,
                        recipe: SoundRecipe::center(knight.sound.0),
                    })?;
                }
                let Some(local) = age.checked_sub(knight.start) else {
                    continue;
                };
                if local == 0 {
                    effect.start(EffectOperation::Model(model(index)))?;
                }
                if local == knight.trail_start {
                    let ticks = (knight.life - knight.trail_start).saturating_sub(1).max(2) as u16;
                    for edges in knight.trails {
                        effect.start(EffectOperation::Trail(trail(index, *edges, ticks)))?;
                    }
                }
                if knight.blow.flash && local == knight.strike {
                    effect.start(EffectOperation::ScreenOverlay(OverlayRamp::Rise {
                        updates: ramp(1)?,
                    }))?;
                }
                if knight.blow.flash && local == knight.strike + 1 {
                    effect.start(EffectOperation::ScreenOverlay(OverlayRamp::Reverse {
                        updates: ramp(7)?,
                    }))?;
                }
                // Knight 11 also strikes the frame point (0, -500, 0).
                if index == 10 && local == knight.strike {
                    effect.start(EffectOperation::Mesh(strike::impact(
                        &strike::KNIGHT_11_FIXED,
                        EffectAnchor::frame(0, world_vec(Vec3::new(0.0, -500.0, 0.0))),
                    )))?;
                }
            }
        }
        for (index, knight) in ROSTER.iter().enumerate() {
            if age != knight.start + knight.strike {
                continue;
            }
            for recipient in 0..recipients_count {
                let mut branch = context.branch(Some(recipient), 0);
                if !knight.blow.impacts.is_empty() {
                    branch.start(strike::impact_frame())?;
                }
                for descriptor in knight.blow.impacts {
                    branch.start(EffectOperation::Mesh(strike::recipient_impact(descriptor)))?;
                }
                if knight.blow.sprites {
                    branch.start(EffectOperation::ParticleBurst(strike::hit_sprites(
                        index,
                        knight.point,
                    )))?;
                }
            }
            // Strike k reveals slots up to `(k + 1) * recipients / 13`.
            let end = (index + 1) * recipients_count / ROSTER.len();
            let mut effect = context.branch(None, 0);
            while self.revealed < end {
                effect.start(EffectOperation::RevealResult(ResultSlot(self.revealed)))?;
                self.revealed += 1;
            }
        }
        // The owner retires; the summon's party restoration guard continues in the actor pool.
        Ok(Flow::until(age >= OWNER_END))
    }
}

/// Returns the operations that knight `index`'s impact children start at its local age `local`.
///
/// | Knight | Child start | Builder |
/// | --- | --- | --- |
/// | 3 | 26 | [`strike::converge`] |
/// | 7 | 30 | [`strike::freeze`] |
/// | 9 | 71 | [`strike::meteor`] |
/// | 13 | 53, 110 | [`strike::pair`]; [`strike::flash`] with a four-frame flash rise at its age 19 and a five-frame reverse at 23 |
fn children(index: usize, local: u32, random: &mut SmallRng) -> Result<Vec<EffectOperation>> {
    let mesh = |recipe: Option<MeshRecipe>| recipe.map(EffectOperation::Mesh).into_iter().collect();
    Ok(match (index, local) {
        (2, 26..=51) => strike::converge(local - 26, random),
        (6, 30..) => mesh(strike::freeze(local - 30)),
        (8, 71..) => mesh(strike::meteor(local - 71, random)),
        (12, 53) => strike::pair()
            .into_iter()
            .map(EffectOperation::Mesh)
            .collect(),
        (12, 110) => vec![EffectOperation::Mesh(strike::flash())],
        (12, 129) => vec![EffectOperation::ScreenOverlay(OverlayRamp::Rise {
            updates: ramp(4)?,
        })],
        (12, 133) => vec![EffectOperation::ScreenOverlay(OverlayRamp::Reverse {
            updates: ramp(5)?,
        })],
        _ => Vec::new(),
    })
}

/// Builds the closing breakup of [`data::CLOSING`] from [`CLOSE`].
fn closing() -> FragmentRecipe {
    let mut breakup = FragmentRecipe::new(CLOSING.0, CLOSING_TICKS);
    breakup.snapshot = FragmentSnapshot::Geometry {
        anchor: FRAME,
        offset: Vec3::ZERO,
        shape: 0.0,
    };
    breakup.motion.path = Some(&CLOSE);
    // The faces draw additively at full intensity; the path darkens them.
    breakup.release.mode = FragmentFade::Additive(&[1.0]);
    // The breakup fills the 320 by 240 view, so it zooms to fill wider windows.
    breakup.cover = true;
    breakup
}

/// Builds the additive gray over the closing triangles that covers the visible area.
///
/// Raw gray 128 holds over closing ticks 0..30, then falls as
/// `(0x1000 - u * 0x1000 / 45) * 0x80 >> 12` over ticks `30 + u`.
fn closing_gray() -> MeshRecipe {
    let samples = (0..i32::from(CLOSING_TICKS))
        .map(|tick| {
            let gray = color::flat(match tick - 30 {
                ..0 => 0x80,
                u => Q12(0x1000 - Q12::ratio(u, 45).0).mul(0x80),
            });
            MeshSample {
                display_mix: Vec4::new(gray, gray, gray, 1.0),
                ..MeshSample::IDENTITY
            }
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: CLOSING_GRAY,
        motion: Some(MeshMotion::Screen(ScreenOrigin::Cover)),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Moves the closing triangles in native rules.
///
/// Every triangle of [`data::CLOSING`] is a record at its integer centroid
/// `c` with delay `d = 25 - (c.y + 0x300c) * 25 / 0x6018`, Q12 scale `s`,
/// shrink `4 + random(20)`, native Euler angles from zero with rates
/// `random(16) - 8` and velocity `n * (1000 + random(500)) >> 12` along its
/// Q12 unit normal `n`. On closing ticks `t` in `0..30` a record with
/// `t <= d < t + 5` turns by its rates and subtracts its shrink from `s`,
/// which scales native Z. Tick 30 replaces the rates with `random(512) - 256`.
/// On ticks `30 + u` a record with `25 - d < u` adds its velocity, multiplies
/// it by `0xf00 >> 12`, subtracts 10 from its Y velocity, turns, scales native
/// X by `s` and fades from gray 255 by `i * 256 / 30` over `i = u - (25 - d)`
/// to black. Records update before each draw; the angles turn X first, then
/// Y, then Z. The records stand in frame 0 turned by native yaw `0x400` and
/// moved by native `(0, -2000, 0)`. Native `(x, y, z)` converts to Bevy
/// frame-local `(x, -y, -z) * 0.01`.
#[derive(Debug)]
struct Closing;

/// Supplies the closing triangle rules.
static CLOSE: Closing = Closing;

/// Holds a closing record's native motion state.
struct ClosingRecord {
    /// Native integer centroid.
    centroid: IVec3,
    /// Bevy frame-local centroid of the triangle.
    center: Vec3,
    /// Native position.
    position: IVec3,
    /// Native velocity per tick.
    velocity: IVec3,
    /// Native Euler angles, `0x1000` per turn.
    angles: IVec3,
    /// Native Euler angle rates per tick.
    rates: IVec3,
    /// Shrink window key in ticks.
    delay: i32,
    /// Q12 scale.
    scale: i32,
    /// Q12 scale subtracted per window tick.
    shrink: i32,
}

impl FragmentPath for Closing {
    fn poses(
        &self,
        faces: &[FragmentFace],
        random: &mut SmallRng,
    ) -> Result<Vec<Vec<FragmentPose>>> {
        let position = |index: u16| -> Result<IVec3> {
            let [x, y, z] = data::CLOSING_POSITIONS
                .get(usize::from(index))
                .context("closing vertex is absent")?;
            Ok(IVec3::new(i32::from(*x), i32::from(*y), i32::from(*z)))
        };
        let mut records = Vec::with_capacity(data::CLOSING.colored.len());
        for face in data::CLOSING.colored {
            let ColoredFace::Triangle { vertices, .. } = face else {
                continue;
            };
            let [a, b, c] = vertices.map(position);
            let (a, b, c) = (a?, b?, c?);
            let centroid = (a + b + c) / 3;
            // The cross product halves until every component fits in 0x4000.
            let mut normal = (a - b).cross(b - c);
            while normal.abs().max_element() > 0x4000 {
                normal >>= 1;
            }
            let unit = (normal.as_vec3().normalize_or_zero() * 4096.0)
                .trunc()
                .as_ivec3();
            let speed = 1000 + random.random_range(0..500);
            let rates = IVec3::new(
                random.random_range(0..16) - 8,
                random.random_range(0..16) - 8,
                random.random_range(0..16) - 8,
            );
            records.push(ClosingRecord {
                centroid,
                center: world_vec((a + b + c).as_vec3() / 3.0),
                position: centroid,
                velocity: Q12Vec3(unit).scale(speed),
                angles: IVec3::ZERO,
                rates,
                delay: 25 - (centroid.y + 0x300c) * 25 / 0x6018,
                scale: 0x1000,
                shrink: 4 + random.random_range(0..20),
            });
        }
        let base = Transform {
            translation: world_vec(Vec3::new(0.0, -2000.0, 0.0)),
            rotation: euler_yxz(IVec3::new(0, 0x400, 0)),
            scale: Vec3::ONE,
        };
        let mut poses = vec![Vec::with_capacity(usize::from(CLOSING_TICKS)); records.len()];
        for tick in 0..i32::from(CLOSING_TICKS) {
            if tick == 30 {
                // The original draws three values for each of 273 reserved records.
                for record in 0..273 {
                    let rates = IVec3::new(
                        random.random_range(0..512) - 256,
                        random.random_range(0..512) - 256,
                        random.random_range(0..512) - 256,
                    );
                    if let Some(record) = records.get_mut(record) {
                        record.rates = rates;
                    }
                }
            }
            for (record, poses) in records.iter_mut().zip(poses.iter_mut()) {
                let mut gray = 255;
                let scale = if tick < 30 {
                    if (tick..tick + 5).contains(&record.delay) {
                        record.angles += record.rates;
                        record.scale -= record.shrink;
                    }
                    Vec3::new(1.0, 1.0, Q12(record.scale).to_f32())
                } else {
                    let moved = tick - 30 - (25 - record.delay);
                    if moved > 0 {
                        record.position += record.velocity;
                        record.velocity = Q12(0xf00).mul_ivec3(record.velocity);
                        record.velocity.y -= 10;
                        record.angles += record.rates;
                        gray = if moved < 30 {
                            255 - moved * 256 / 30
                        } else {
                            0
                        };
                    }
                    Vec3::new(Q12(record.scale).to_f32(), 1.0, 1.0)
                };
                let face = Transform {
                    translation: world_vec(record.position.as_vec3()),
                    rotation: euler_xyz(record.angles),
                    scale,
                };
                poses.push((base.mul_transform(face), 1.0 - gray.max(0) as f32 / 255.0));
            }
        }
        faces
            .iter()
            .map(|face| {
                let (record, poses) = records
                    .iter()
                    .zip(&poses)
                    .find(|(record, _)| record.center.distance_squared(face.centroid) < 1e-6)
                    .context("closing face does not match a closing triangle")?;
                // The triangle turns about its record's integer centroid.
                let offset = face.centroid - world_vec(record.centroid.as_vec3());
                ensure!(offset.is_finite(), "closing face offset is non-finite");
                Ok(poses
                    .iter()
                    .map(|(transform, darkness)| FragmentPose {
                        texture_offset: Vec2::ZERO,
                        translation: transform.transform_point(offset) - face.centroid,
                        rotation: transform.rotation,
                        scale: transform.scale,
                        darkness: *darkness,
                    })
                    .collect())
            })
            .collect()
    }
}
