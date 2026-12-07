//! Defines ATMIC's atomic blast: a rising core in the arena center, a beam to each recipient and hits around it.
//!
//! Atomic Ray plays this effect. [`Atmic`] runs a branch for each result
//! recipient, starting four ticks apart. Each branch simulates its parts in
//! native units and draws them on every tick. Positions are native absolute
//! points; native `(x, y, z)` converts to Bevy `(x, -y, -z) * 0.01`.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Captures the recipient point `T`, starts the ground disc and requests a stage fade to Q12 `0x1000` over 20 ticks. The root plays sound `0xcf` at the acting enemy. |
//! | 10, 15, 20, 25 | Starts a smoke mesh. |
//! | 20 | Starts the core. |
//! | 30..=37 | Starts a ground spark and a dome at a random ground point each tick. |
//! | 30 | Starts the beam and its two end glows toward `T`. |
//! | 50 | Starts six orbiting rings around `T`. |
//! | 51..=79 | Starts a `HIT1..4` hit near the live recipient point each tick. |
//! | 87..=93 | Starts a `BAKU1` blast near the live recipient point each tick. |
//! | 90 | Reveals the result, plays sound `0xfa` at the recipient and requests a stage fade to zero over 20 ticks. |
//! | 100 | Ends the branch; the root returns after the last branch ends. |
//!
//! # Parts
//!
//! Mesh colors keep `k` of 255 and mix toward black. A direct control `c`
//! keeps `2c` below 128, else 255. A fade control `c` keeps `255 - (c >> 4)`.
//! The ground disc sets a black tint before the other meshes draw on each
//! tick; the smoke, `SOTO` and dome meshes keep it.
//!
//! | Part | Placement and transform | Color | Draws |
//! | --- | --- | --- | --- |
//! | Ground `ZIMEN` | Origin, Q12 scale `0x600 * age` through age 7, then `0x3000`. | Fade control `g << 9`. | 100 |
//! | Smoke `KEMU` | Origin, native Euler `(0, 64 * age, 0)`, Q12 axes `(0x800 + 250a, 0x4000 - 800a, 0x800 + 250a)`. | Direct control `128 - 4 * age`. | 20 |
//! | Core `SOTO1..5` | Core point, Q12 scale `11264`; the mesh index follows the core cursor. | Direct control `16 * (8 - f)`. | 80 |
//! | Core `UCHIA`, `UCHIB` | Core point, Q12 scale `11264`. | Fade control `f << 9`. | 80 |
//! | Core `KUEISA` | Core point, native Euler `(0, 64 * age, 64 * age)`, Q12 scale `4608`. | Fade control `f << 9`. | 80 |
//! | Dome `DOMU`, `DOSOTO` | Ground point, native Euler `(0, 64 * age, 0)`, Q12 scale `400 * age`. | Direct control `16 * I`. | 28 |
//! | Dome `SOKO` | As `DOMU`. | Fade control `0x1000 - 512 * I`. | 28 |
//!
//! - Ground fade `g` starts at 0 and rises by one after each draw past age 92.
//! - The core starts at native `(0, -400, 0)` with Y velocity `-140`. After each
//!   draw a negative velocity moves the core and rises by 10; the core comes
//!   to rest at native Y `-1450`. From the draw where the velocity reaches zero
//!   the cursor advances once per draw through the 33-entry mesh table and
//!   wraps from 32 to 1. Core fade `f` starts at 0 and rises by one after each
//!   draw past age 72.
//! - Dome intensity `I` is 8 through age 19, then `28 - age`. After the meshes
//!   the dome draws `HIKARI2` facing the camera at Q12 scale
//!   `0x1000 + 0x400 * (age % 2)`.
//! - Ground sparks draw `ELEC1` or `ELEC2` facing the camera at Q12 scale
//!   `0x1800` with groups `0..=13`, then `2..=15`.
//! - The beam starts on age 30 from the core point `C` of that tick. `D` is
//!   the direction basis toward `T` and `E = C + D * (0, 0, 600)`. `ELECBI`
//!   draws 48 ticks at `E`, turned by `D` times native Euler
//!   `(0, -0x400, 0x400)`, at Q12 axes `(0x2000, (|T - E| << 12) / 900)`. The
//!   end glows `HIKARI12` at `E` and `HIKARI2` at `T` face the camera 800
//!   native units toward the camera, at Q12 scale
//!   `0x1000 + 0x1000 * v + 0x400 * (age % 2)` for glow `v`, for 48 ticks.
//! - Ring `k` in `0..6` orbits `T` on a circle of radius 800 turned by native
//!   Euler `(0, 0, 0xaa * k - 0x200)`, from a random angle by `0x100` per
//!   tick, at Q12 scale `0x1800 + 0x200 * (random % 4)`. RGB is 128 through
//!   age 22, then `16 * (30 - age)`. It draws 30 ticks.
//! - Hits play their groups once at Q12 scale `0x2000`, blasts at `0x4000`,
//!   at a native offset in `[-500, 499]` per axis.
//!
//! # Differences
//!
//! - (a, d) The original keeps the ground fade, the core fade, the core cursor
//!   and the beam direction in storage that all branches and later casts
//!   share, and never resets them. Each branch here starts them at their
//!   initial value 0 and samples its own core.

use super::fade::{stage_fade, FadeRequest};
use super::frames::continued;
use crate::native::{native, word, world};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::{euler_xyz, euler_yxz, from_native_matrix};
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorRadial, ArenaFadeRecipe, ArenaTarget, BasisFrame, EffectAnchor, EffectOperation,
        FrameHeading, FrameRecipe, FrameSlot, MeshAnimation, MeshAssetId, MeshRecipe, MeshSample,
        ParticleDistribution, ParticleRecipe, PointSelection, SoundRecipe, SpriteAssetId,
        SpriteBasis, SpriteChoice, SpriteColor, SpriteOrientation, SpritePlayback, SpriteRecipe,
        SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use crate::direction_basis;

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::{borrow::Cow, sync::Arc};

/// Declares a mesh at the native descriptor multiplier 25 with textures in `textures`.
const fn mesh(asset: usize, path: &'static str, textures: Option<&'static str>) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale: 25.0,
        texture_directory: textures,
        ..MeshSource::new(asset, path, MeshBlend::Fixed(EffectBlend::Additive))
    })
}

/// Declares a sprite bank of `groups` groups on `texture` with palette row `palette`.
///
/// Rows are the table's packed palette `>> 6` minus the texture's palette origin 480.
const fn bank(
    asset: usize,
    table: &'static str,
    texture: &'static str,
    groups: usize,
    palette: u8,
) -> EffectAsset {
    EffectAsset::Sprite(SpriteSource {
        palette,
        ..SpriteSource::new(
            asset,
            table,
            SpriteTextures::Single(texture),
            SpriteFrames::Range {
                start: 0,
                end: groups,
            },
            EffectBlend::Additive,
        )
    })
}

/// Defines the VFS directory of textures outside the effect folder.
const ROOT: Option<&str> = Some("ff7/data/battle");
/// Defines the VFS path of the spark, glow and ring texture.
const GLOW_TEXTURE: &str = "ff7/data/battle/atomic03.tex";
/// Defines the VFS path of the hit texture.
const HIT_TEXTURE: &str = "ff7/data/battle/atomic01.tex";

/// Declares ATMIC's meshes, sprite banks and its dispatch entry.
pub(crate) static ATMIC: EffectScript = EffectScript {
    name: "atmic",
    assets: &[
        mesh(ZIMEN.0, "ff7/data/battle/zimen.rsd", None),
        mesh(KUEISA.0, "ff7/data/battle/special/atmic/kueisa.rsd", None),
        mesh(2, "ff7/data/battle/special/atmic/soto1.rsd", ROOT),
        mesh(3, "ff7/data/battle/special/atmic/soto2.rsd", ROOT),
        mesh(4, "ff7/data/battle/special/atmic/soto3.rsd", ROOT),
        mesh(5, "ff7/data/battle/special/atmic/soto4.rsd", ROOT),
        mesh(6, "ff7/data/battle/special/atmic/soto5.rsd", ROOT),
        mesh(DOMU.0, "ff7/data/battle/special/atmic/domu.rsd", None),
        mesh(DOSOTO.0, "ff7/data/battle/special/atmic/dosoto.rsd", None),
        mesh(SOKO.0, "ff7/data/battle/special/atmic/soko.rsd", None),
        mesh(UCHIA.0, "ff7/data/battle/uchia.rsd", None),
        mesh(UCHIB.0, "ff7/data/battle/uchib.rsd", None),
        mesh(KEMU.0, "ff7/data/battle/special/atmic/kemu.rsd", None),
        bank(
            14,
            "ff7/data/battle/special/atmic/elec1.s",
            GLOW_TEXTURE,
            16,
            3,
        ),
        bank(
            15,
            "ff7/data/battle/special/atmic/elec2.s",
            GLOW_TEXTURE,
            16,
            3,
        ),
        bank(HIKARI12.0, "ff7/data/battle/hikari12.s", GLOW_TEXTURE, 1, 9),
        bank(
            HIKARI2.0,
            "ff7/data/battle/special/atmic/hikari2.s",
            GLOW_TEXTURE,
            1,
            10,
        ),
        bank(
            ELECBI.0,
            "ff7/data/battle/elecbi.s",
            "ff7/data/battle/atomic00.tex",
            6,
            4,
        ),
        bank(
            MARU.0,
            "ff7/data/battle/special/atmic/maru.s",
            GLOW_TEXTURE,
            1,
            8,
        ),
        bank(
            21,
            "ff7/data/battle/special/atmic/hit1.s",
            HIT_TEXTURE,
            12,
            1,
        ),
        bank(
            22,
            "ff7/data/battle/special/atmic/hit2.s",
            HIT_TEXTURE,
            12,
            1,
        ),
        bank(
            23,
            "ff7/data/battle/special/atmic/hit3.s",
            HIT_TEXTURE,
            12,
            1,
        ),
        bank(
            24,
            "ff7/data/battle/special/atmic/hit4.s",
            HIT_TEXTURE,
            12,
            1,
        ),
        bank(
            BAKU.0,
            "ff7/data/battle/special/atmic/baku1.s",
            "ff7/data/battle/atomic02.tex",
            16,
            5,
        ),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Selects the `ZIMEN` ground disc.
const ZIMEN: MeshAssetId = MeshAssetId(0);
/// Selects the `KUEISA` core ring.
const KUEISA: MeshAssetId = MeshAssetId(1);
/// Selects the first core shell `SOTO1`; `SOTO2..5` follow it.
const SOTO: usize = 2;
/// Selects the `DOMU` dome.
const DOMU: MeshAssetId = MeshAssetId(7);
/// Selects the `DOSOTO` dome shell.
const DOSOTO: MeshAssetId = MeshAssetId(8);
/// Selects the `SOKO` dome base.
const SOKO: MeshAssetId = MeshAssetId(9);
/// Selects the `UCHIA` inner core.
const UCHIA: MeshAssetId = MeshAssetId(10);
/// Selects the `UCHIB` inner core.
const UCHIB: MeshAssetId = MeshAssetId(11);
/// Selects the `KEMU` smoke.
const KEMU: MeshAssetId = MeshAssetId(12);

/// Selects the `ELEC1` spark bank; `ELEC2` follows it.
const ELEC: usize = 14;
/// Selects the `HIKARI12` beam start glow.
const HIKARI12: SpriteAssetId = SpriteAssetId(17);
/// Selects the `HIKARI2` glow.
const HIKARI2: SpriteAssetId = SpriteAssetId(18);
/// Selects the `ELECBI` beam.
const ELECBI: SpriteAssetId = SpriteAssetId(19);
/// Selects the `MARU` ring.
const MARU: SpriteAssetId = SpriteAssetId(20);
/// Selects the `HIT1` bank; `HIT2..4` follow it.
const HIT: usize = 21;
/// Selects the `BAKU1` blast.
const BAKU: SpriteAssetId = SpriteAssetId(25);

/// Lists the core mesh table; each entry adds to [`SOTO`].
const CORE_TABLE: [usize; 33] = [
    0, 1, 1, 1, 2, 2, 2, 3, 3, 3, 4, 4, 4, 1, 1, 2, 2, 3, 3, 4, 4, 1, 1, 2, 2, 3, 3, 4, 4, 1, 2, 3,
    4,
];

/// Lists the ground spark groups by age.
const SPARK_GROUPS: [usize; 28] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15,
];

/// Lists the beam groups by age.
const BEAM_GROUPS: [usize; 48] = [
    0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 0, 1, 2, 3, 4, 5, 0, 1,
    2, 3, 4, 5, 0, 1, 2, 3, 4, 5, 0, 1, 2, 3, 4, 5,
];

/// Starts [recipient branches](crate#recipient-branches) four ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);
/// Defines the [recipient branch](crate#recipient-branches) length in ticks.
const BRANCH_TICKS: u32 = 100;
/// Defines the branch age that reveals the result.
const RESULT_AGE: u32 = 90;
/// Selects the frame whose origin is the world origin.
const WORLD: usize = 0;

/// Continuity key of the `ZIMEN` ground disc.
const GROUND_KEY: u16 = 0;
/// Continuity keys of the smoke meshes, plus the branch age at their start over 5.
const SMOKE_KEY: u16 = 1;
/// Continuity keys of the four core meshes.
const CORE_KEY: u16 = 8;
/// Continuity keys of the domes, five per dome.
const DOME_KEY: u16 = 12;
/// Continuity keys of the orbiting rings.
const RING_KEY: u16 = 52;

/// Holds the rising core.
#[derive(Clone)]
struct Core {
    /// Native Y of the core point; X and Z stay 0.
    height: i32,
    /// Native Y velocity per battle frame.
    velocity: i32,
    /// Index into [`CORE_TABLE`].
    cursor: usize,
    /// Core fade.
    fade: i32,
    /// Number of finished draws.
    age: u32,
}

/// Holds a dome and its ground spark at a ground point.
#[derive(Clone)]
struct Dome {
    /// Native ground point.
    point: IVec3,
    /// Spark bank variant: 0 or 1.
    variant: usize,
    /// Number of finished draws.
    age: u32,
    /// First of the five continuity keys of the spark, the dome meshes and the glow.
    key: u16,
}

/// Holds an orbiting ring.
#[derive(Clone)]
struct Ring {
    /// Bevy rotation of the orbit plane.
    tilt: Quat,
    /// Native orbit angle in `0x1000` units per turn.
    angle: i32,
    /// Native Q12 scale.
    scale: i32,
    /// Number of finished draws.
    age: u32,
    /// Continuity key of the ring sprite.
    key: u16,
}

/// Holds the beam and its end glows.
#[derive(Clone)]
struct Beam {
    /// Native first end point `E`.
    start: IVec3,
    /// Bevy sprite Euler angles of the beam sheet, absent for a degenerate direction.
    angles: Option<Vec3>,
    /// Native Q12 length scale.
    length: i32,
    /// Number of finished draws.
    age: u32,
}

/// Holds a recipient branch's parts.
#[derive(Clone)]
struct Lane {
    /// Native recipient point `T` captured on branch age 0.
    target: IVec3,
    /// Ground disc age and fade.
    ground: (u32, i32),
    /// Smoke ages and continuity keys.
    smoke: Vec<(u32, u16)>,
    /// The core, present from branch age 20.
    core: Option<Core>,
    /// Domes and sparks.
    domes: Vec<Dome>,
    /// The beam, present from branch age 30.
    beam: Option<Beam>,
    /// Orbiting rings.
    rings: Vec<Ring>,
}

/// Plays recipient-spaced atomic blasts and result reveals.
#[derive(Clone)]
struct Atmic {
    /// Branch state keyed by recipient index, absent without a recipient point.
    lanes: Vec<(usize, Lane)>,
}

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: Atmic = Atmic { lanes: Vec::new() };

impl EffectBehavior for Atmic {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            let requests: Vec<FadeRequest> = (0..context.recipients as u32)
                .flat_map(|branch| {
                    [(0, 0x1000), (RESULT_AGE, 0)].map(|(age, target)| FadeRequest {
                        age: 4 * branch + age,
                        target,
                        ticks: 20,
                    })
                })
                .collect();
            let samples = stage_fade(&requests);
            let mut root = context.branch(None, 0);
            root.start(EffectOperation::CaptureFrame(FrameRecipe {
                slot: FrameSlot(WORLD),
                origin: EffectAnchor::INVOCATION,
                // A zero axis mask places the frame at the world origin; heading +Z keeps world axes.
                axes: Vec3::ZERO,
                heading: FrameHeading::Direction(Vec3::Z),
                offset: Vec3::ZERO,
                reach: None,
                floor: false,
            }))?;
            root.start(EffectOperation::sound(SoundRecipe::at(
                0xcf,
                EffectAnchor::source(PointSelection::Attachment(0)),
            )))?;
            root.start(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(samples),
                    // The stage color bytes are cleared to black.
                    color: Vec3::ZERO,
                },
                target: ArenaTarget::Modulate,
            })?;
        }
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            let live = context
                .recipient_points
                .get(recipient)
                .and_then(|point| point.as_ref())
                .map(|point| native(point.position));
            if age == 0 {
                if let Some(target) = live {
                    self.lanes.push((
                        recipient,
                        Lane {
                            target,
                            ground: (0, 0),
                            smoke: Vec::new(),
                            core: None,
                            domes: Vec::new(),
                            beam: None,
                            rings: Vec::new(),
                        },
                    ));
                }
            }
            let Some((_, lane)) = self.lanes.iter_mut().find(|(owner, _)| *owner == recipient)
            else {
                continue;
            };
            let mut operations = Vec::new();
            births(context, lane, age, live, &mut operations);
            draw(lane, &mut operations);
            if age == RESULT_AGE {
                operations.push(EffectOperation::RevealRecipient);
                operations.push(EffectOperation::sound(SoundRecipe::at(
                    0xfa,
                    EffectAnchor::recipient(PointSelection::Attachment(0)),
                )));
            }
            let mut branch = context.branch(Some(recipient), 0);
            branch.start_all(operations)?;
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)?,
        ))
    }
}

/// Starts the parts that branch age `age` births, before the parts draw.
fn births(
    context: &mut EffectContext,
    lane: &mut Lane,
    age: u32,
    live: Option<IVec3>,
    operations: &mut Vec<EffectOperation>,
) {
    if (10..30).contains(&age) && age.is_multiple_of(5) {
        lane.smoke.push((0, SMOKE_KEY + (age / 5) as u16));
    }
    if age == 20 {
        lane.core = Some(Core {
            height: -400,
            velocity: -140,
            cursor: 0,
            fade: 0,
            age: 0,
        });
    }
    if (30..38).contains(&age) {
        let point = IVec3::new(
            context.random.random_range(-2000..2000),
            0,
            context.random.random_range(-2000..2000),
        );
        lane.domes.push(Dome {
            point,
            variant: context.random.random_range(0..2),
            age: 0,
            key: DOME_KEY + 5 * (age - 30) as u16,
        });
    }
    if age == 30 {
        // The beam starts at the core point of this tick.
        let center = IVec3::new(0, lane.core.as_ref().map_or(-400, |core| core.height), 0);
        let basis = direction_basis((lane.target - center).as_vec3());
        let start = basis.map_or(center, |basis| {
            center + (basis * Vec3::new(0.0, 0.0, 600.0)).as_ivec3()
        });
        // The remaining distance narrows to a signed word before the Q12 scale (d << 12) / 900.
        let distance = i32::from((lane.target - start).as_vec3().length() as i16);
        lane.beam = Some(Beam {
            start,
            angles: basis.map(|basis| {
                euler(from_native_matrix(&basis) * euler_xyz(IVec3::new(0, -0x400, 0x400)))
            }),
            length: word(Q12::ratio(distance, 900).0),
            age: 0,
        });
    }
    if age == 50 {
        for ring in 0..6 {
            lane.rings.push(Ring {
                tilt: euler_yxz(IVec3::new(0, 0, 0xaa * ring - 0x200)),
                angle: context.random.random_range(0..0x1000),
                scale: 0x1800 + 0x200 * context.random.random_range(0..4),
                age: 0,
                key: RING_KEY + ring as u16,
            });
        }
    }
    let hit = if (51..80).contains(&age) {
        Some((
            SpriteAssetId(HIT + context.random.random_range(0..4)),
            1,
            2.0,
        ))
    } else if (87..94).contains(&age) {
        Some((BAKU, 5, 4.0))
    } else {
        None
    };
    if let (Some((bank, palette, scale)), Some(point)) = (hit, live) {
        let offset = IVec3::new(
            context.random.random_range(-500..500),
            context.random.random_range(-500..500),
            context.random.random_range(-500..500),
        );
        operations.push(sprite(
            bank,
            palette,
            SpritePlayback::Bank,
            point + offset,
            Vec2::splat(scale),
            1.0,
            SpriteOrientation::Camera,
            0.0,
        ));
    }
}

/// Draws every live part of `lane` for a tick and advances the part states.
fn draw(lane: &mut Lane, operations: &mut Vec<EffectOperation>) {
    let (ground_age, ground_fade) = &mut lane.ground;
    if *ground_age < 100 {
        let scale = if *ground_age < 8 {
            0x600 * *ground_age as i32
        } else {
            0x3000
        };
        operations.push(continued(
            mesh_draw(
                ZIMEN,
                IVec3::ZERO,
                Quat::IDENTITY,
                Vec3::splat(Q12(scale).to_f32()),
                black(fade_kept(*ground_fade << 9)),
            ),
            GROUND_KEY,
        ));
        if *ground_age > 92 {
            *ground_fade += 1;
        }
        *ground_age += 1;
    }
    for (age, key) in &mut lane.smoke {
        let a = *age as i32;
        operations.push(continued(
            mesh_draw(
                KEMU,
                IVec3::ZERO,
                euler_yxz(IVec3::new(0, 64 * a, 0)),
                Vec3::new(
                    (0x800 + 250 * a) as f32,
                    (0x4000 - 800 * a) as f32,
                    (0x800 + 250 * a) as f32,
                ) / 4096.0,
                color::keep(color::modulation(128 - 4 * a)),
            ),
            *key,
        ));
        *age += 1;
    }
    lane.smoke.retain(|(age, _)| *age < 20);
    if let Some(core) = lane.core.as_mut().filter(|core| core.age < 80) {
        let point = IVec3::new(0, core.height, 0);
        let a = core.age as i32;
        let shell = SOTO + CORE_TABLE.get(core.cursor).cloned().unwrap_or(0);
        // Native Q12 scale 11264 is 2.75.
        let scale = Vec3::splat(Q12(11264).to_f32());
        operations.push(continued(
            mesh_draw(
                MeshAssetId(shell),
                point,
                Quat::IDENTITY,
                scale,
                color::keep(color::modulation(16 * (8 - core.fade))),
            ),
            CORE_KEY,
        ));
        let inner = black(fade_kept(core.fade << 9));
        for (key, part) in [(CORE_KEY + 1, UCHIA), (CORE_KEY + 2, UCHIB)] {
            operations.push(continued(
                mesh_draw(part, point, Quat::IDENTITY, scale, inner),
                key,
            ));
        }
        operations.push(continued(
            mesh_draw(
                KUEISA,
                point,
                euler_yxz(IVec3::new(0, 64 * a, 64 * a)),
                Vec3::splat(Q12(4608).to_f32()),
                inner,
            ),
            CORE_KEY + 3,
        ));
        let advance = if core.velocity < 0 {
            core.height += core.velocity;
            core.velocity += 10;
            core.velocity == 0
        } else {
            true
        };
        if advance {
            core.cursor = if core.cursor >= 32 {
                1
            } else {
                core.cursor + 1
            };
        }
        if core.age > 72 {
            core.fade += 1;
        }
        core.age += 1;
    }
    for dome in &mut lane.domes {
        let a = dome.age as i32;
        operations.push(continued(
            sprite(
                SpriteAssetId(ELEC + dome.variant),
                3,
                hold(SPARK_GROUPS.get(dome.age as usize).cloned().unwrap_or(0)),
                dome.point,
                Vec2::splat(1.5),
                1.0,
                SpriteOrientation::Camera,
                0.0,
            ),
            dome.key,
        ));
        let intensity = if a < 20 { 8 } else { 28 - a };
        let rotation = euler_yxz(IVec3::new(0, 64 * a, 0));
        let scale = Vec3::splat(Q12(400 * a).to_f32());
        for (key, part) in [(dome.key + 1, DOMU), (dome.key + 2, DOSOTO)] {
            operations.push(continued(
                mesh_draw(
                    part,
                    dome.point,
                    rotation,
                    scale,
                    color::keep(color::modulation(16 * intensity)),
                ),
                key,
            ));
        }
        operations.push(continued(
            mesh_draw(
                SOKO,
                dome.point,
                rotation,
                scale,
                black(fade_kept(0x1000 - 512 * intensity)),
            ),
            dome.key + 3,
        ));
        operations.push(continued(
            sprite(
                HIKARI2,
                10,
                hold(0),
                dome.point,
                Vec2::splat(Q12(0x1000 + 0x400 * (a % 2)).to_f32()),
                1.0,
                SpriteOrientation::Camera,
                0.0,
            ),
            dome.key + 4,
        ));
        dome.age += 1;
    }
    lane.domes.retain(|dome| dome.age < 28);
    if let Some(beam) = lane.beam.as_mut().filter(|beam| beam.age < 48) {
        if let Some(angles) = beam.angles {
            operations.push(sprite(
                ELECBI,
                4,
                hold(BEAM_GROUPS.get(beam.age as usize).cloned().unwrap_or(0)),
                beam.start,
                Vec2::new(2.0, Q12(beam.length).to_f32()),
                1.0,
                SpriteOrientation::Euler {
                    basis: SpriteBasis::Frame(BasisFrame::Anchor),
                    angles: VectorSpread::Fixed { value: angles },
                    rates: VectorSpread::Fixed { value: Vec3::ZERO },
                },
                0.0,
            ));
        }
        let pulse = 0x400 * (beam.age % 2) as i32;
        for (variant, (bank, palette, point)) in
            [(HIKARI12, 9, beam.start), (HIKARI2, 10, lane.target)]
                .into_iter()
                .enumerate()
        {
            operations.push(sprite(
                bank,
                palette,
                hold(0),
                point,
                Vec2::splat(Q12(0x1000 + 0x1000 * variant as i32 + pulse).to_f32()),
                1.0,
                SpriteOrientation::Camera,
                // Native view-ray offset -800 moves the glow 8 world units toward the camera.
                -8.0,
            ));
        }
        beam.age += 1;
    }
    for ring in &mut lane.rings {
        // The orbit point is T + tilt * (cos * 800 >> 12, 0, sin * 800 >> 12) in native axes.
        let orbit = IVec3::new(
            Trig::F64RoundMasked.cos(Angle(ring.angle)).mul(800),
            0,
            Trig::F64RoundMasked.sin(Angle(ring.angle)).mul(800),
        );
        let offset = ring.tilt * world(orbit);
        // RGB 128 through age 22, then 16 * (30 - age).
        let color = color::modulation(if ring.age < 23 {
            128
        } else {
            16 * (30 - ring.age) as i32
        });
        operations.push(continued(
            sprite(
                MARU,
                8,
                hold(0),
                lane.target + native(offset),
                Vec2::splat(Q12(ring.scale).to_f32()),
                color,
                SpriteOrientation::Camera,
                0.0,
            ),
            ring.key,
        ));
        ring.angle += 0x100;
        ring.age += 1;
    }
    lane.rings.retain(|ring| ring.age < 30);
}

/// Returns the kept color of a fade mesh control: `255 - (control >> 4)`, zero past 255.
fn fade_kept(control: i32) -> i32 {
    let q = control >> 4;
    if q < 256 {
        (255 - q) & 255
    } else {
        0
    }
}

/// Returns the mix toward black that keeps `kept` of 255 of the colors.
fn black(kept: i32) -> Vec4 {
    Vec4::new(0.0, 0.0, 0.0, 1.0 - kept.clamp(0, 255) as f32 / 255.0)
}

/// Converts a Bevy rotation to the sprite Euler angles that compose `Ry * Rx * Rz`.
fn euler(rotation: Quat) -> Vec3 {
    let (y, x, z) = rotation.to_euler(EulerRot::YXZ);
    Vec3::new(x, y, z)
}

/// Returns a one-tick playback of source group `frame`.
fn hold(frame: usize) -> SpritePlayback {
    SpritePlayback::Hold {
        frame: SpriteChoice::Fixed(frame),
        ticks: 1,
    }
}

/// Builds a one-tick mesh at native `point` with Bevy `rotation`, `scale` and display mix `mix`.
fn mesh_draw(
    mesh: MeshAssetId,
    point: IVec3,
    rotation: Quat,
    scale: Vec3,
    mix: Vec4,
) -> EffectOperation {
    EffectOperation::Mesh(MeshRecipe {
        anchor: EffectAnchor::frame(WORLD, world(point)).unshifted(),
        mesh,
        animation: MeshAnimation::Samples(Arc::new([MeshSample {
            transform: Transform {
                rotation,
                scale,
                ..Transform::IDENTITY
            },
            display_mix: mix,
            ..MeshSample::IDENTITY
        }])),
        ..MeshRecipe::DEFAULT
    })
}

/// Builds a sprite at native `point` with quad scale `scale`, neutral-relative brightness `color`,
/// `orientation` and camera-ray offset `radial` in Bevy world units.
#[allow(clippy::too_many_arguments)]
fn sprite(
    bank: SpriteAssetId,
    palette: u8,
    playback: SpritePlayback,
    point: IVec3,
    scale: Vec2,
    color: f32,
    orientation: SpriteOrientation,
    radial: f32,
) -> EffectOperation {
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor {
                radial: AnchorRadial::Fixed { distance: radial },
                ..EffectAnchor::frame(WORLD, world(point))
            },
            assets: SpriteChoice::Fixed(bank),
            palettes: SpriteChoice::Fixed(palette),
            playback,
            scale: SpriteScale::Fixed { scale },
            color: SpriteColor::gray(color),
            orientation,
            ..SpriteRecipe::DEFAULT
        },
        count: 1,
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: Vec3::ZERO },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        ..ParticleRecipe::DEFAULT
    })
}
