//! Defines Cosmo Memory's star dome, energy gathering, beam and explosion.
//!
//! [`CosmoMemory`] runs an invocation-wide timeline in two frames. The source
//! frame sits `1000` native units above the acting actor's eleventh attachment
//! point and faces the invocation position, the center of the targets. The
//! target frame sits on the ground at the invocation position with world axes.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Darkens the arena to black over 16 frames and plays sounds `0x128` and `0x1aa`. |
//! | 20 | Starts the three `STER` star domes for 120 frames and the `P_N1`, `P_N2` and `KOU` core for 150 frames. |
//! | 40..=129 | Births a `KOU1` mesh that converges on the core and a `JO_A` flash where it ends. |
//! | 50 | Starts three rings of sixteen `TAMA` stars that orbit the core for 120 frames. |
//! | 135 | Starts the `SENKOU1` flash for 30 frames. |
//! | 140 | Plays sound `0x182` and starts the `HADO` beam with its eight-mesh cycle for 30 frames. |
//! | 170 | Plays sounds `0x20d` and `0x25a`, starts the additive screen overlay and the `HIKARI` explosion with its eight-mesh cycle for 60 frames. |
//! | 171..=230 | Moves the camera focus by native Y `+64` and `-64` on alternate frames. |
//! | 170..=219 | Births a rising rock on each frame. |
//! | 170..=229 | Births four `KEMU` smoke sprites on each frame. |
//! | 170, 175, ..., 195 | Starts an expanding `WA` ring. |
//! | 230 | Reveals every result. |
//! | 250 | Returns the arena over 12 frames and returns; the arena fade holds the action until it ends. |
//!
//! # Lead-in
//!
//! The star domes, the core and the orbit use world axes at the source frame's
//! origin. Copy `c` of the star dome sits at native `(0, 0, (c - 1) * 800)` turned by
//! pitch `age * 16` and yaw `age * 16 + 0x400` (native `Ry * Rx`) at Q12 scale
//! `0x1000 - age * 40`, and its mesh turns by that rotation followed by yaw
//! `age * ((c + 1) * 16 + 32)` at Q12 scale `0x7f00 - age * 270`,
//! times `0xa00` for the outer copies. Its black mix falls to zero over the first
//! 16 frames. The core's Q12 scale starts at `0x400`, grows by `64` per frame for
//! 120 frames and shrinks by `256` per frame for 30 frames. A converging mesh
//! starts at native `(0, 0, 4000)` from the core, turned in world axes by a
//! random pitch and yaw in `0..0x1000`. It moves a truncated tenth of that
//! offset per frame for nine frames at Q12 scale `0x3000`. A compiled pitch of
//! `-0x400` and a travel basis turn its native local -Y axis (Bevy +Y) onto the
//! travel direction and keep its local X horizontal. Its flash
//! shows for eight frames at Q12 scale `0x2000` with raw gray `128 - age * 16`.
//! The orbit radius is `600` native units times a Q12 scale that starts at
//! `0x400`, grows by `128` per frame for 40 frames and shrinks by `72` per frame.
//! Star `s` of ring `p` sits at native `(600 cos t, 600 sin t, 0)` times that
//! scale, `t = s * 0x100 + age * 128`, turned by native `Rx(age * 64) * Ry(p * 0x555)`.
//!
//! # Beam and explosion
//!
//! The source frame's native +Z points toward the targets. The flash and the
//! beam stand along the line toward the targets. The flash
//! grows by Q12 `1500` per frame and mixes toward black by `age / 16`. The beam
//! has X/Z Q12 scale `0x5000 - age * 600` and Y scale `0x4000`; it shows about half
//! of its source color until its black mix rises from age 22. The explosion has
//! X/Z Q12 scale `0x1000 + age * 400`, Y scale `0x7f00` and black mix
//! `age * 68 / 0x1000`. Rocks and smoke start on the ground `age * 70 + 400`
//! native units from the target center at a random angle. Rocks rise `400`
//! native units and roll `0x100` per frame for ten frames at Q12 scale `0x800` or
//! `0x2000`. Smoke shows the eight `KEMU` groups at Q12 scale `0x4000` in raw gray
//! `64`. Rings grow by Q12 `2000` per frame and mix toward black by `age / 16`.
//!
//! Native `(x, y, z)` converts to Bevy `(x, -y, -z) * 0.01`; native X turns keep
//! their sign and native Y and Z turns reverse. Raw packet gray doubles below
//! `128`.
//!
//! The screen overlay starts at raw RGB `(240, 240, 240)`; red falls by `4` per
//! frame and green and blue by `10` per frame to zero over 24 frames, so it turns
//! red over its sixty frames.

use crate::direction_basis;
use crate::native::{world, world_vec};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::{euler_yxz, from_native_matrix};
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, QuadSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        ArenaFadeRecipe, ArenaTarget, CameraOffset, CameraRecipe, EffectAnchor, EffectOperation,
        FrameHeading, FrameRecipe, FrameSlot, LockRelease, MeshAnimation, MeshAssetId, MeshMotion,
        MeshRecipe, MeshSample, ParticleDistribution, ParticleIntegrator, ParticleRecipe,
        PointSelection, RadialSample, ScreenOrigin, SoundRecipe, SoundVoice, SpriteAngle,
        SpriteAssetId, SpriteChoice, SpriteColor, SpritePlayback, SpriteRecipe, SpriteSample,
        SpriteScale, SpriteTrack, TrackPlane, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::Result;
use bevy::prelude::*;
use lifestream_types::SoundChannel;
use rand::RngExt;
use std::{
    borrow::Cow,
    f32::consts::{FRAC_PI_2, PI},
    iter,
    sync::Arc,
};

const START_SOUND: u16 = 0x128;
const START_SECOND_SOUND: u16 = 0x1aa;
const BEAM_SOUND: u16 = 0x182;
const EXPLOSION_SOUND: u16 = 0x20d;
const EXPLOSION_SECOND_SOUND: u16 = 0x25a;

/// Declares a mesh at descriptor multiplier `scale` with textures in `textures`.
const fn mesh(
    asset: usize,
    descriptor: &'static str,
    textures: &'static str,
    scale: f32,
) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        // The native descriptor multiplier precedes world-unit conversion.
        scale,
        texture_directory: Some(textures),
        ..MeshSource::new(asset, descriptor, MeshBlend::Fixed(EffectBlend::Additive))
    })
}

/// Names the local resource directory.
const LOCAL: &str = "ff7/data/battle/limit3/c_m";

/// Names the archive root directory.
const ROOT: &str = "ff7/data/battle";

/// Identifies the star dome mesh.
const STER: usize = 0;
/// Identifies the first core mesh.
const P_N1: usize = 1;
/// Identifies the second core mesh.
const P_N2: usize = 2;
/// Identifies the converging mesh.
const KOU1: usize = 3;
/// Identifies the transfer flash mesh.
const SENKOU1: usize = 4;
/// Identifies the beam mesh; the cycle meshes follow it.
const HADO: usize = 5;
/// Identifies the first beam cycle mesh; eight meshes follow in order.
const HADO_CYCLE: usize = 6;
/// Identifies the ring mesh.
const WA: usize = 14;
/// Identifies the first rock mesh; four variants follow in order.
const ROCKS: usize = 15;
/// Identifies the first explosion cycle mesh; eight meshes follow in order.
const BAKU_CYCLE: usize = 19;
/// Identifies the explosion core mesh.
const HIKARI: usize = 27;
/// Identifies the screen overlay quad.
const OVERLAY: usize = 28;

/// Declares the meshes, sprite banks and dispatch entry.
pub(crate) static COSMO_MEMORY: EffectScript = EffectScript {
    name: "cosmo-memory",
    assets: &[
        mesh(STER, "ff7/data/battle/limit3/c_m/ster.rsd", LOCAL, 25.0),
        mesh(P_N1, "ff7/data/battle/p_n1.rsd", LOCAL, 25.0),
        mesh(P_N2, "ff7/data/battle/p_n2.rsd", LOCAL, 25.0),
        mesh(KOU1, "ff7/data/battle/limit3/c_m/kou1.rsd", LOCAL, 25.0),
        mesh(
            SENKOU1,
            "ff7/data/battle/limit3/c_m/senkou1.rsd",
            LOCAL,
            25.0,
        ),
        mesh(HADO, "ff7/data/battle/limit3/c_m/hado.rsd", LOCAL, 25.0),
        mesh(6, "ff7/data/battle/limit3/c_m/hado1.rsd", LOCAL, 25.0),
        mesh(7, "ff7/data/battle/hado2.rsd", LOCAL, 25.0),
        mesh(8, "ff7/data/battle/hado3.rsd", LOCAL, 25.0),
        mesh(9, "ff7/data/battle/hado4.rsd", LOCAL, 25.0),
        mesh(10, "ff7/data/battle/hado5.rsd", LOCAL, 25.0),
        mesh(11, "ff7/data/battle/hado6.rsd", LOCAL, 25.0),
        mesh(12, "ff7/data/battle/hado7.rsd", ROOT, 25.0),
        mesh(13, "ff7/data/battle/hado8.rsd", ROOT, 25.0),
        mesh(WA, "ff7/data/battle/limit3/c_m/wa.rsd", LOCAL, 100.0),
        mesh(15, "ff7/data/battle/limit3/c_m/iwa1.rsd", LOCAL, 25.0),
        mesh(16, "ff7/data/battle/limit3/c_m/iwa2.rsd", LOCAL, 25.0),
        mesh(17, "ff7/data/battle/limit3/c_m/isi1.rsd", LOCAL, 25.0),
        mesh(18, "ff7/data/battle/limit3/c_m/isi4.rsd", LOCAL, 25.0),
        mesh(19, "ff7/data/battle/limit3/c_m/baku1.rsd", LOCAL, 25.0),
        mesh(20, "ff7/data/battle/baku2.rsd", LOCAL, 25.0),
        mesh(21, "ff7/data/battle/baku3.rsd", LOCAL, 25.0),
        mesh(22, "ff7/data/battle/baku4.rsd", LOCAL, 25.0),
        mesh(23, "ff7/data/battle/baku5.rsd", LOCAL, 25.0),
        mesh(24, "ff7/data/battle/baku6.rsd", LOCAL, 25.0),
        mesh(25, "ff7/data/battle/baku7.rsd", ROOT, 25.0),
        mesh(26, "ff7/data/battle/baku8.rsd", ROOT, 25.0),
        mesh(HIKARI, "ff7/data/battle/limit3/c_m/hikari.rsd", LOCAL, 25.0),
        EffectAsset::Sprite(SpriteSource::new(
            0,
            "ff7/data/battle/limit3/c_m/tama.s",
            SpriteTextures::Single("ff7/data/battle/cosmo02.tex"),
            SpriteFrames::Range { start: 0, end: 1 },
            EffectBlend::Additive,
        )),
        // The flash table has no texture of its own and draws from the common effect page.
        EffectAsset::Sprite(SpriteSource::new(
            1,
            "ff7/data/battle/limit3/c_m/jo_a.s",
            SpriteTextures::Single("ff7/data/battle/seffect3.tex"),
            SpriteFrames::Indices(&[0, 1, 1, 1, 1, 1, 1, 1]),
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            2,
            "ff7/data/battle/limit3/c_m/kou.s",
            SpriteTextures::Single("ff7/data/battle/cosmo02.tex"),
            SpriteFrames::Range { start: 0, end: 2 },
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            3,
            "ff7/data/battle/limit3/c_m/kemu.s",
            SpriteTextures::Single("ff7/data/battle/cosmo02.tex"),
            SpriteFrames::Range { start: 0, end: 8 },
            EffectBlend::Additive,
        )),
        EffectAsset::Quad(QuadSource::viewport(
            MeshAssetId(OVERLAY),
            EffectBlend::Additive,
        )),
    ],
    entries: &EffectScriptEntry::start(&COSMO_MEMORY_START),
};

/// Supplies the state cloned at each Cosmo Memory invocation.
static COSMO_MEMORY_START: CosmoMemory = CosmoMemory {
    flashes: Vec::new(),
};

/// Gathers energy above the acting actor, fires the beam and explodes at the targets.
#[derive(Clone)]
struct CosmoMemory {
    /// Converging-mesh flashes waiting for their birth age, with their source-frame point.
    flashes: Vec<(u32, Vec3)>,
}

/// Identifies the source frame above the acting actor.
const SOURCE: usize = 0;

/// Identifies the target frame at the invocation position.
const TARGET: usize = 1;

/// Identifies the world-aligned frame at the source frame's origin.
const CORE: usize = 2;

/// Defines the age that starts the domes and the core.
const CORE_AGE: u32 = 20;

/// Defines the first converging-mesh age.
const CONVERGE_AGE: u32 = 40;

/// Defines the converging-mesh count, one per frame.
const CONVERGE_COUNT: u32 = 90;

/// Defines the converging-mesh travel frames.
const CONVERGE_TICKS: u32 = 9;

/// Defines the age that starts the orbit rings.
const ORBIT_AGE: u32 = 50;

/// Defines the age that starts the transfer flash.
const FLASH_AGE: u32 = 135;

/// Defines the age that starts the beam.
const BEAM_AGE: u32 = 140;

/// Defines the beam lifetime in battle frames.
const BEAM_TICKS: u32 = 30;

/// Defines the age that starts the explosion.
const BLAST_AGE: u32 = 170;

/// Defines the explosion lifetime in battle frames.
const BLAST_TICKS: u32 = 60;

/// Defines the age that reveals every result.
const REVEAL_AGE: u32 = 230;

/// Defines the age that starts returning the arena and returns the root.
const RESTORE_AGE: u32 = 250;

/// Defines the length of the arena fade: the return ends 12 frames after [`RESTORE_AGE`].
const FADE_AGES: u32 = RESTORE_AGE + 12;

/// Returns a mesh clip in a frame from a sample generator.
fn clip(mesh: usize, frame: usize, samples: impl Iterator<Item = MeshSample>) -> EffectOperation {
    EffectOperation::Mesh(MeshRecipe {
        mesh: MeshAssetId(mesh),
        anchor: EffectAnchor::frame(frame, Vec3::ZERO),
        animation: MeshAnimation::Samples(samples.collect()),
        ..MeshRecipe::DEFAULT
    })
}

/// Returns the converging mesh rotation for native velocity `velocity`.
///
/// The native direction basis of the velocity follows the compiled pitch
/// `-0x400`, which turns the mesh first. Returns `None` for a vertical
/// velocity, whose degenerate basis collapses the mesh to a line.
fn converge_facing(velocity: IVec3) -> Option<Quat> {
    direction_basis(velocity.as_vec3())
        .map(|basis| from_native_matrix(&basis) * euler_yxz(IVec3::new(-0x400, 0, 0)))
}

/// Returns a black mix weight from a native Q12 interpolation control.
fn black(control: i32) -> Vec4 {
    Vec4::new(0.0, 0.0, 0.0, (control.clamp(0, 0x1000) as f32) / 4096.0)
}

/// Returns the core's Q12 scale at a core age.
fn core_scale(age: i32) -> i32 {
    if age < 120 {
        0x400 + 64 * age
    } else {
        0x2400 - 256 * (age - 120)
    }
}

/// Returns the orbit's Q12 scale at an orbit age.
fn orbit_scale(age: i32) -> i32 {
    if age < 40 {
        0x400 + 128 * age
    } else {
        0x1800 - 72 * (age - 40)
    }
}

impl EffectBehavior for CosmoMemory {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            let mut effect = context.branch(None, 0);
            // The battle lock ends when the owner starts to return the arena, before the effect ends.
            effect.start(EffectOperation::LockBattle(LockRelease::Ticks(
                RESTORE_AGE as u16,
            )))?;
            effect.start(EffectOperation::CaptureFrame(FrameRecipe {
                slot: FrameSlot(SOURCE),
                origin: EffectAnchor::source(PointSelection::Attachment(10)),
                axes: Vec3::ONE,
                heading: FrameHeading::Toward(EffectAnchor::INVOCATION),
                // Native Y -1000 raises the frame by 10 Bevy units.
                offset: Vec3::new(0.0, 10.0, 0.0),
                reach: None,
                floor: false,
            }))?;
            // The converging meshes start and turn in world axes around the core.
            effect.start(EffectOperation::CaptureFrame(FrameRecipe {
                slot: FrameSlot(CORE),
                origin: EffectAnchor::source(PointSelection::Attachment(10)),
                axes: Vec3::ONE,
                heading: FrameHeading::Direction(Vec3::Z),
                offset: Vec3::new(0.0, 10.0, 0.0),
                reach: None,
                floor: false,
            }))?;
            effect.start(EffectOperation::CaptureFrame(FrameRecipe {
                slot: FrameSlot(TARGET),
                origin: EffectAnchor::INVOCATION.ground(),
                axes: Vec3::ONE,
                heading: FrameHeading::Direction(Vec3::Z),
                offset: Vec3::ZERO,
                reach: None,
                floor: false,
            }))?;
            // Stage fade 0x1000 over 16 frames, held, then back over 12 frames from age 250.
            effect.start(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(
                        (0..FADE_AGES)
                            .map(|age| match age {
                                0..16 => (age + 1) as f32 / 16.0,
                                16..RESTORE_AGE => 1.0,
                                _ => 1.0 - (age + 1 - RESTORE_AGE).min(12) as f32 / 12.0,
                            })
                            .collect(),
                    ),
                    color: Vec3::ZERO,
                },
                target: ArenaTarget::Mix,
            })?;
            effect.start(EffectOperation::sound(SoundRecipe::center(START_SOUND)))?;
            effect.start(EffectOperation::Sound {
                voice: SoundVoice::Channel(SoundChannel::Channel2),
                recipe: SoundRecipe::center(START_SECOND_SOUND),
            })?;
        }
        if age == CORE_AGE {
            let mut effect = context.branch(None, 0);
            for copy in 0..3i32 {
                effect.start(clip(
                    STER,
                    CORE,
                    (0..120i32).map(move |age| {
                        let inner = Q12(0x1000 - age * 40).to_f32();
                        let base = Quat::from_rotation_y(-Angle(age * 16 + 0x400).radians())
                            * Quat::from_rotation_x(Angle(age * 16).radians());
                        let outer = if copy == 1 { 1.0 } else { Q12(0xa00).to_f32() };
                        let turn = Quat::from_rotation_y(
                            -((age * ((copy + 1) * 16 + 32)) as f32) * Angle::RADIANS_PER_UNIT,
                        );
                        MeshSample {
                            transform: Transform {
                                translation: base
                                    * world_vec(Vec3::new(0.0, 0.0, ((copy - 1) * 800) as f32))
                                    * inner,
                                rotation: base * turn,
                                scale: Vec3::splat(
                                    inner * Q12(0x7f00 - age * 270).to_f32() * outer,
                                ),
                            },
                            // The shared phase reaches 16 after 16 frames: control 0x1000 - phase * 256.
                            display_mix: black(0x1000 - age.min(16) * 256),
                            ..MeshSample::IDENTITY
                        }
                    }),
                ))?;
            }
            for mesh in [P_N1, P_N2] {
                effect.start(clip(
                    mesh,
                    CORE,
                    (0..150).map(|age| MeshSample::scaled(Q12(core_scale(age)).to_f32())),
                ))?;
            }
            let samples: Arc<[SpriteSample]> = (0..150)
                .map(|age| SpriteSample {
                    offset: Vec2::ZERO,
                    scale: Vec2::splat(Q12(core_scale(age)).to_f32()),
                    roll: 0.0,
                    radial: RadialSample::Offset { distance: 0.0 },
                })
                .collect();
            effect.start(EffectOperation::Sprite(SpriteRecipe {
                assets: SpriteChoice::Fixed(SpriteAssetId(2)),
                playback: SpritePlayback::Cycle { ticks: 150 },
                anchor: EffectAnchor::frame(CORE, Vec3::ZERO),
                track: Some(Arc::new(SpriteTrack {
                    plane: TrackPlane::Camera,
                    samples,
                    orientation: SpriteAngle::Fixed { angle: 0.0 },
                })),
                ..SpriteRecipe::DEFAULT
            }))?;
        }
        if (CONVERGE_AGE..CONVERGE_AGE + CONVERGE_COUNT).contains(&age) {
            // Native offset: (0, 0, 4000) turned by random pitch and yaw in 0..0x1000.
            let turn = euler_yxz(IVec3::new(
                context.random.random_range(0..0x1000),
                context.random.random_range(0..0x1000),
                0,
            ));
            // Native (0, 0, 4000) is Bevy (0, 0, -4000); native integer words keep Y and Z negated.
            let bevy = turn * Vec3::new(0.0, 0.0, -4000.0);
            // The Q12 product shifts right by 12, which rounds toward negative infinity.
            let offset = Vec3::new(bevy.x, -bevy.y, -bevy.z).floor().as_ivec3();
            // Velocity is the negated offset over ten, truncated toward zero.
            let velocity = -offset / 10;
            let point = |step: u32| {
                let native = offset + velocity * step as i32;
                world(native)
            };
            // A vertical velocity collapses the mesh, so only its flash is visible.
            if let Some(facing) = converge_facing(velocity) {
                context.branch(None, 0).start(clip(
                    KOU1,
                    CORE,
                    (0..CONVERGE_TICKS).map(|step| MeshSample {
                        transform: Transform {
                            translation: point(step),
                            rotation: facing,
                            // Q12 0x3000 is 3.
                            scale: Vec3::splat(3.0),
                        },
                        ..MeshSample::IDENTITY
                    }),
                ))?;
            }
            // The mesh moves after its last draw, so the flash starts at the updated position.
            self.flashes
                .push((age + CONVERGE_TICKS, point(CONVERGE_TICKS)));
        }
        let (due, waiting): (Vec<_>, Vec<_>) =
            self.flashes.drain(..).partition(|(birth, _)| *birth == age);
        self.flashes = waiting;
        for (_, point) in due {
            // The flash runs in the actor callback pool, so it does not hold the action.
            context
                .branch(None, 0)
                .start(EffectOperation::detached(EffectOperation::Sprite(
                    SpriteRecipe {
                        assets: SpriteChoice::Fixed(SpriteAssetId(1)),
                        color: SpriteColor::Steps(&FLASH_COLORS),
                        anchor: EffectAnchor::frame(CORE, point),
                        // Q12 0x2000 is 2.
                        scale: SpriteScale::uniform(2.0),
                        ..SpriteRecipe::DEFAULT
                    },
                )))?;
        }
        if age == ORBIT_AGE {
            for plane in 0..3i32 {
                for point in 0..16i32 {
                    let path: Arc<[Vec3]> = (0..120i32)
                        .map(|age| {
                            let scale = Q12(orbit_scale(age)).to_f32();
                            let angle = Angle(point * 0x100 + age * 128).radians();
                            // Native Rx(pitch) * Ry(yaw) is Bevy Rx(pitch) * Ry(-yaw).
                            let ring = Quat::from_rotation_x(Angle(age * 64).radians())
                                * Quat::from_rotation_y(-Angle(plane * 0x555).radians());
                            // The star lies at native (600 cos, 600 sin, 0), truncated.
                            let star = Vec3::new(
                                (angle.cos() * 600.0).floor(),
                                (angle.sin() * 600.0).floor(),
                                0.0,
                            );
                            ring * world_vec(star * scale)
                        })
                        .collect();
                    let start = path.first().cloned().unwrap_or(Vec3::ZERO);
                    context
                        .branch(None, 0)
                        .start(EffectOperation::ParticleBurst(ParticleRecipe {
                            sprite: SpriteRecipe {
                                assets: SpriteChoice::Fixed(SpriteAssetId(0)),
                                playback: SpritePlayback::Hold {
                                    frame: SpriteChoice::Fixed(0),
                                    ticks: 120,
                                },
                                anchor: EffectAnchor::frame(CORE, start),
                                ..SpriteRecipe::DEFAULT
                            },
                            integrator: ParticleIntegrator::Path(path),
                            ..ParticleRecipe::DEFAULT
                        }))?;
                }
            }
        }
        // The source frame's +Z points toward the targets, native +Z away from them, so a
        // half turn about Y converts native frame axes; native pitch -0x400 then turns
        // the meshes' native -Y onto the line toward the targets.
        let pitch = Quat::from_rotation_y(PI) * Quat::from_rotation_x(-FRAC_PI_2);
        if age == FLASH_AGE {
            context.branch(None, 0).start(clip(
                SENKOU1,
                SOURCE,
                (0..30).map(|age| MeshSample {
                    transform: Transform {
                        rotation: pitch,
                        scale: Vec3::splat(Q12(age * 1500).to_f32()),
                        ..Transform::IDENTITY
                    },
                    display_mix: black(age * 256),
                    ..MeshSample::IDENTITY
                }),
            ))?;
        }
        let beam_sample = |age: i32| {
            // The phase starts at 8 and falls by one after each draw on ages 22..=29;
            // the source factor 16 * phase - 1 leaves about half the color at phase 8.
            let phase = 8 - (age - 21).clamp(0, 8);
            MeshSample {
                transform: Transform {
                    rotation: pitch,
                    scale: Vec3::new(
                        Q12(0x5000 - age * 600).to_f32(),
                        4.0,
                        Q12(0x5000 - age * 600).to_f32(),
                    ),
                    ..Transform::IDENTITY
                },
                display_mix: black(0x1000 - phase * 256),
                ..MeshSample::IDENTITY
            }
        };
        if age == BEAM_AGE {
            let mut effect = context.branch(None, 0);
            effect.start(EffectOperation::sound(SoundRecipe::center(BEAM_SOUND)))?;
            effect.start(clip(HADO, SOURCE, (0..BEAM_TICKS as i32).map(beam_sample)))?;
        }
        if let Some(beam) = age.checked_sub(BEAM_AGE).filter(|beam| *beam < BEAM_TICKS) {
            // The cycle draws one of eight meshes on each frame.
            context.branch(None, 0).start(clip(
                HADO_CYCLE + (beam & 7) as usize,
                SOURCE,
                iter::once(beam_sample(beam as i32)),
            ))?;
        }
        let blast_sample = |age: i32| MeshSample {
            transform: Transform::from_scale(Vec3::new(
                Q12(0x1000 + age * 400).to_f32(),
                Q12(0x7f00).to_f32(),
                Q12(0x1000 + age * 400).to_f32(),
            )),
            display_mix: black(age * 68),
            ..MeshSample::IDENTITY
        };
        if age == BLAST_AGE {
            let mut effect = context.branch(None, 0);
            effect.start(EffectOperation::sound(SoundRecipe::center(EXPLOSION_SOUND)))?;
            effect.start(EffectOperation::Sound {
                voice: SoundVoice::Channel(SoundChannel::Channel2),
                recipe: SoundRecipe::center(EXPLOSION_SECOND_SOUND),
            })?;
            // Raw overlay red starts at 240 and falls by 4 per frame; green and blue
            // fall by 10 per frame to zero over the first 24 frames.
            effect.start(EffectOperation::Mesh(MeshRecipe {
                mesh: MeshAssetId(OVERLAY),
                motion: Some(MeshMotion::Screen(ScreenOrigin::CENTER)),
                animation: MeshAnimation::Samples(
                    (0..BLAST_TICKS as i32)
                        .map(|age| {
                            let green = color::flat(240 - 10 * age.min(24));
                            MeshSample {
                                display_mix: Vec4::new(
                                    color::flat(240 - 4 * age),
                                    green,
                                    green,
                                    1.0,
                                ),
                                ..MeshSample::IDENTITY
                            }
                        })
                        .collect(),
                ),
                ..MeshRecipe::DEFAULT
            }))?;
            effect.start(clip(
                HIKARI,
                TARGET,
                (0..BLAST_TICKS as i32).map(blast_sample),
            ))?;
        }
        if age == BLAST_AGE + 1 {
            // Explosion age a moves the published focus by native Y +64 (even a) or -64
            // (odd a) after its draw, so the view shows it from the next frame. Native +Y
            // is Bevy -Y at 0.01.
            let samples = (0..BLAST_TICKS)
                .map(|age| CameraOffset {
                    eye: Vec3::ZERO,
                    focus: Vec3::new(0.0, if age % 2 == 0 { -0.64 } else { 0.64 }, 0.0),
                    turn: Quat::IDENTITY,
                })
                .collect();
            context
                .branch(None, 0)
                .start(EffectOperation::Camera(CameraRecipe {
                    ticks: BLAST_TICKS as u16,
                    samples: Cow::Owned(samples),
                }))?;
        }
        if let Some(blast) = age
            .checked_sub(BLAST_AGE)
            .filter(|blast| *blast < BLAST_TICKS)
        {
            context.branch(None, 0).start(clip(
                BAKU_CYCLE + (blast & 7) as usize,
                TARGET,
                iter::once(blast_sample(blast as i32)),
            ))?;
            let radius = (blast * 70 + 400) as f32 * BATTLE_SCALE;
            if blast < 50 {
                let angle = context.random.random_range(0..0x1000) as f32 * Angle::RADIANS_PER_UNIT;
                let variant = context.random.random_range(0..4usize);
                let scale = if variant < 2 { 0.5 } else { 2.0 };
                let mut roll = 0.0;
                let place = Vec3::new(angle.cos(), 0.0, angle.sin()) * radius;
                context.branch(None, 0).start(clip(
                    ROCKS + variant,
                    TARGET,
                    (0..10).map(|step| {
                        let sample = MeshSample {
                            transform: Transform {
                                // Native Y -400 per frame rises 4 Bevy units per frame.
                                translation: place + Vec3::new(0.0, 4.0 * step as f32, 0.0),
                                // A native roll is a Bevy roll in the opposite direction.
                                rotation: Quat::from_rotation_z(-roll * Angle::RADIANS_PER_UNIT),
                                scale: Vec3::splat(scale),
                            },
                            ..MeshSample::IDENTITY
                        };
                        roll += 0x100 as f32;
                        sample
                    }),
                ))?;
            }
            // The smoke runs in the actor callback pool, so it does not hold the action.
            context.branch(None, 0).start(EffectOperation::detached(
                EffectOperation::ParticleBurst(ParticleRecipe {
                    sprite: SpriteRecipe {
                        assets: SpriteChoice::Fixed(SpriteAssetId(3)),
                        // Raw gray 0x40.
                        color: SpriteColor::gray(color::modulation(0x40)),
                        anchor: EffectAnchor::frame(TARGET, Vec3::ZERO),
                        // Q12 0x4000 is 4.
                        scale: SpriteScale::uniform(4.0),
                        ..SpriteRecipe::DEFAULT
                    },
                    count: 4,
                    distribution: ParticleDistribution::Independent {
                        position: VectorSpread::HorizontalRing {
                            radius,
                            step: 0.0,
                            height: 0.0,
                        },
                        velocity: VectorSpread::Fixed { value: Vec3::ZERO },
                    },
                    ..ParticleRecipe::DEFAULT
                }),
            ))?;
        }
        if (BLAST_AGE..=BLAST_AGE + 25).contains(&age) && (age - BLAST_AGE).is_multiple_of(5) {
            context.branch(None, 0).start(clip(
                WA,
                TARGET,
                (0..30).map(|age| MeshSample {
                    transform: Transform::from_scale(Vec3::splat(Q12(age * 2000).to_f32())),
                    display_mix: black(age * 256),
                    ..MeshSample::IDENTITY
                }),
            ))?;
        }
        if age == REVEAL_AGE {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age >= RESTORE_AGE))
    }
}

/// Lists the flash colors: raw gray `128 - age * 16`.
static FLASH_COLORS: [Vec4; 8] = {
    let mut colors = [Vec4::ONE; 8];
    let mut age = 1;
    while age < 8 {
        let value = color::modulation(128 - 16 * age as i32);
        colors[age] = Vec4::new(value, value, value, 1.0);
        age += 1;
    }
    colors
};
