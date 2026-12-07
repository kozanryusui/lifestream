//! Defines DEADSEF, Safer Sephiroth's death: lines and rings, a fracture of the body and a whiteout.
//!
//! Safer Sephiroth's actions `0x3c3` and `0x3c4` play [`DEADSEF`](crate::enemy::deadsef::DEADSEF)
//! (`SUMMON/LASTBOSS`). [`Deadsef`] runs a 711-update owner. On age 0 it saves
//! the native point `S` of actor 4 (the first enemy slot), which places the
//! camera program, the rings and the starting line center `C`. Every child
//! addresses actor 4 and the party slots directly, independent of the action's
//! source and targets.
//!
//! # Owner timeline
//!
//! | Owner age | Operations |
//! | --- | --- |
//! | 0 | Starts the camera program; plays the group sound `0x2da`; hides the party and its selection pointer and freezes its status colors through age 710; darkens the arena to stage fade `0x400` over ten frames; starts the flash timetable; holds actor 4's motion and starts its white pulse. |
//! | 2 | Fades the music to volume 0 over 300 sound driver ticks (five seconds). |
//! | 0..=199 | Actor 4's fade word is `((sin(a * 0x3000 / 200 + 0xc00) + 0x1000) / 2) >> 1`, a white pulse of 1.5 periods between 0 and `0x800`. |
//! | 60..=199 | The line emitter adds 160 and the ring emitter 128 to their accumulators on each update and start a child per 256: 87 lines and 70 rings. |
//! | 199 | Hides actor 4 and ends its motion hold. |
//! | 200..=709 | Snapshots actor 4's age-199 pose into the fracture faces and draws the fracture (510 draws); after each draw the fracture root and `C` move by native Z `-30`. |
//! | 650 | Starts the whiteout: additive gray `trunc(a * 0x1000 / 60) * 255 >> 12` for `a < 60`, then 255 until the battle ends. |
//! | 710 | Releases every recipient and returns; the camera program ends after 750 updates. |
//!
//! # Children
//!
//! `r` is a random value in `0..0x8000`. Q12 values divide by `0x1000`.
//!
//! | Child | Lifetime | Rule |
//! | --- | --- | --- |
//! | Flash | 484 | On ages 0, 10, 40, 100, 105, 130, 180, 200, 267, 287, 292, 327, 349, 362, 432 and 482 raises the scene's white overlay over two frames; two updates later fades it over six. |
//! | `LINE` | 45 | Camera-facing mesh at the current `C`. Native Euler `(0, 0, p)`, where the shared phase `p` adds `0x400 + (r & 0x7ff)` per birth; X scale `0x400 + (r & 0x3ff)` and native local Y `-(r % 200 + 100)`. Black tint with fade control `0x1000 - trunc(a * 0x1000 / 20)` on ages 0..=19, 0 on 20..=24 and `trunc((a - 25) * 0x1000 / 20)` on 25..=44. |
//! | `CIRCLE1` | 4 | Camera-facing mesh at `S + (r % 1600 - 800)` per axis with base scale `b = r & 0x7ff`. Q12 scales `0`, `b * 2896 >> 12`, `b` and `b - (b * 1200 >> 12)` on ages 0..=3. |
//! | Fracture | 510 | See below. |
//!
//! The ring scales come from the eased progress `e(p) = sin(p / 4)` (Q12) at
//! `p = 0, 2048`, and its complement for the second half: `sin(512) = 2896`.
//!
//! # Fracture
//!
//! Every face of `ENEMY331.DAT` is posed by actor 4's age-199 model points
//! in native battle coordinates and split into its truncated centroid and
//! corner offsets. Each face gets a delay `d = trunc((c.z + 3700 + r % 200) *
//! 450 / 3700)` and a Z velocity `v = -(r % 5)`. Fracture draw `n` first updates
//! every face with `t = n - d`:
//!
//! | `t` | Update |
//! | --- | --- |
//! | `< 0` | None. |
//! | `0..=39` | `v = (v * 0xf00 >> 12) - 5`, `c.z += v`; every corner X/Y becomes `x * 0xf00 >> 12`; corner 0 Z adds 20 and corner 2 Z subtracts 20; the white mix becomes `trunc(t * 0x1000 / 40)`. |
//! | `40..=59` | `c.z -= 500`. |
//! | `60` | Every corner becomes zero, so the face draws as a point. |
//!
//! The draw adds the root offset `(0, 0, -30 n)`. Textured faces draw their
//! gray byte and colored faces their vertex colors, mixed toward white by the
//! face's mix weight; every face is opaque.
//!
//! # Camera
//!
//! The program publishes native coordinates relative to `S` without rotation.
//! Linear moves add `trunc((target - start) / 199)` per update and do not snap
//! to the target, so the definition lists the reached points.
//!
//! | Ages | Focus | Eye |
//! | --- | --- | --- |
//! | 0..=39 | `(0, -300, 0)` | `(0, -300, 3000)` |
//! | 40..=238 | Moves to `(0, -101, 0)`. | Moves to `(-995, -897, 4990)`. |
//! | 239..=748 | Holds. | Holds. |
//!
//! # Materials
//!
//! `LINE` and `CIRCLE1` use descriptor flags `0x40b1` (additive) and the
//! descriptor multiplier 200. `CIRCLE1` draws with fade control 0, which keeps
//! the source colors. The fracture's textured faces sample `ENEMY331` with
//! palette row 0.
//!
//! Native `(x, y, z)` converts to Bevy `(x, -y, -z) * 0.01`.
//!
//! # Differences
//!
//! - The line children read the center that the fracture moves; the original's
//!   callback slot order decides whether a line draws before or after the
//!   fracture's move in a frame. Lifestream applies the move of every earlier
//!   fracture draw (callback-pool side effect).
//! - The original's children run on the update of their birth only when the
//!   callback pool gives them a slot after their parent. Lifestream starts
//!   every child on its birth update (callback-pool side effect).
//! - The original snapshots the body on age 199 and releases actor 4's
//!   motion hold then; Lifestream holds the hidden actor's motion one more
//!   update and snapshots the same pose when the fracture starts on age 200
//!   (no visible difference).
//! - The original keeps the party and actor 4 hidden, the arena darkened and
//!   the music volume after the effect ends; the whiteout covers the screen
//!   from age 710 until the battle ends. Lifestream ends the party and actor
//!   hiding and the arena darkening with the effect at age 749, under the full
//!   whiteout, so no difference shows.
//! - The original's sound group also plays `0x2db`, whose sound atlas entry
//!   holds no data on PC, so it plays nothing.
//! - The original also sets the party's presentation bit `0x01` for the rest
//!   of the battle; the party stays hidden while it is set, so it has no
//!   visible result.

use crate::native::{native, word, world_float};
use crate::random::{centered, rand15, rand_mod};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, JointSource, MeshSource, TextureSource},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        ActorFadeRecipe, ActorGroup, ActorLease, ActorLeaseKind, ArenaFadeRecipe, ArenaTarget,
        CameraCommand, CameraMotion, CameraProgramSource, EffectAnchor, EffectOperation,
        FadeActors, FadeWrite, FrameHeading, FrameRecipe, FrameSlot, JointAssetId, LockRelease,
        MeshAnimation, MeshAssetId, MeshMotion, MeshRecipe, MeshSample, OverlayRamp,
        PointSelection, Shard, ShardPath, ShardPose, ShardRecipe, SoundRecipe, SoundVoice,
        StageCoincident, StageSelection, TextureAssetId,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::rngs::SmallRng;
use std::{borrow::Cow, num::NonZeroU8};

const START_SOUND: u16 = 0x2da;

/// Declares DEADSEF's meshes, fracture geometry and texture.
pub(crate) static DEADSEF: EffectScript = EffectScript {
    name: "deadsef",
    assets: &[
        // Native descriptor multipliers precede world-unit conversion.
        EffectAsset::Mesh(MeshSource {
            scale: 200.0,
            cull: false,
            ..MeshSource::new(
                CIRCLE.0,
                "ff7/data/battle/circle1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 200.0,
            cull: false,
            ..MeshSource::new(
                LINE.0,
                "ff7/data/battle/summon/lastboss/line.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Joints(JointSource {
            asset: BODY,
            container: "ff7/data/battle/enemy331.dat",
        }),
        EffectAsset::Texture(TextureSource {
            asset: BODY_TEXTURE,
            texture: "ff7/data/battle/enemy331.tex",
            palette: 0,
        }),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Plays the owner timeline and simulates the line and ring emitters.
#[derive(Clone)]
struct Deadsef {
    /// Native point of actor 4 saved on age 0.
    source: Option<IVec3>,
    /// Live line children.
    lines: Vec<Line>,
    /// Line emitter accumulator.
    line_sum: i32,
    /// Ring emitter accumulator.
    ring_sum: i32,
    /// Shared line phase in native angle units.
    phase: i32,
}

/// Holds a line child's birth values.
#[derive(Clone, Copy)]
struct Line {
    /// Owner age of the child's first draw.
    birth: u32,
    /// Native Z angle.
    angle: i32,
    /// Q12 X scale.
    scale: i32,
    /// Native local Y translation.
    offset: i32,
}

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: Deadsef = Deadsef {
    source: None,
    lines: Vec::new(),
    line_sum: 0,
    ring_sum: 0,
    phase: 0,
};

/// Identifies the world-axis frame at the world origin.
const WORLD: usize = 0;

/// Identifies the `CIRCLE1` mesh.
const CIRCLE: MeshAssetId = MeshAssetId(0);
/// Identifies the `LINE` mesh.
const LINE: MeshAssetId = MeshAssetId(1);
/// Identifies the fracture geometry.
const BODY: JointAssetId = JointAssetId(0);
/// Identifies the fracture texture.
const BODY_TEXTURE: TextureAssetId = TextureAssetId(0);

/// Defines the original actor index of the body: the first enemy slot.
const BODY_ACTOR: u16 = 4;

/// Defines the owner age that releases the recipients and returns.
const RETURN_AGE: u32 = 710;
/// Defines the camera program lifetime in battle frames.
const CAMERA_TICKS: u16 = 750;
/// Defines the owner age that starts the emitters.
const EMIT_AGE: u32 = 60;
/// Defines the owner age after the last emitter update.
const EMIT_END: u32 = 200;
/// Defines the owner age that snapshots and hides the body.
const SNAPSHOT_AGE: u32 = 199;
/// Defines the owner age of the first fracture draw.
const FRACTURE_AGE: u32 = 200;
/// Defines the owner age that starts the whiteout.
const WHITEOUT_AGE: u32 = 650;
/// Defines the owner age that fades the music.
const MUSIC_AGE: u32 = 2;

/// Defines the fracture draw count.
const FRACTURE_TICKS: u16 = 510;
/// Defines the line lifetime in battle frames.
const LINE_TICKS: u32 = 45;

/// Lists the flash timetable ages that raise the white overlay.
const FLASHES: [u32; 16] = [
    0, 10, 40, 100, 105, 130, 180, 200, 267, 287, 292, 327, 349, 362, 432, 482,
];

/// Defines the stage fade that the arena darkens to, Q12.
const STAGE_FADE: u32 = 0x400;

/// Converts native battle coordinates to Bevy world units: `(x, -y, -z) * 0.01`.
const fn at(x: i32, y: i32, z: i32) -> Vec3 {
    Vec3::new(
        x as f32 * BATTLE_SCALE,
        -(y as f32) * BATTLE_SCALE,
        -(z as f32) * BATTLE_SCALE,
    )
}

/// Defines the camera program relative to `S` in Bevy world units.
///
/// The linear targets are the reached points:
/// `-300 + 199 * trunc(300 / 199) = -101`, and for the eye
/// `(0, -300, 3000) + 199 * (trunc(-1000 / 199), trunc(-700 / 199), trunc(2000 / 199))
/// = (-995, -897, 4990)`.
static CAMERA: &[CameraCommand] = &[
    CameraCommand::focus(CameraMotion::Set(at(0, -300, 0))),
    CameraCommand::eye(CameraMotion::Set(at(0, -300, 3000))),
    CameraCommand::focus(CameraMotion::Hold(40)),
    CameraCommand::eye(CameraMotion::Hold(40)),
    CameraCommand::focus(CameraMotion::Linear {
        ticks: 199,
        target: at(0, -101, 0),
    }),
    CameraCommand::eye(CameraMotion::Linear {
        ticks: 199,
        target: at(-995, -897, 4990),
    }),
    CameraCommand::focus(CameraMotion::Hold(510)),
    CameraCommand::eye(CameraMotion::Hold(510)),
    CameraCommand::End,
];

impl EffectBehavior for Deadsef {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            let body = context
                .actor_points
                .iter()
                .flatten()
                .chain(context.recipient_points.iter().flatten())
                .find(|actor| actor.identity == BODY_ACTOR)
                .context("DEADSEF requires actor 4 among the bound actors")?;
            self.source = Some(native(body.position));
        }
        let source = self.source.context("DEADSEF source point is missing")?;
        let mut operations = Vec::new();
        if age == 0 {
            // The battle lock ends when the owner releases the recipients.
            operations.push(EffectOperation::LockBattle(LockRelease::Ticks(
                RETURN_AGE as u16,
            )));
            operations.extend(start(source)?);
        }
        if age == MUSIC_AGE {
            operations.push(EffectOperation::MusicVolume {
                ticks: 300,
                target: 0,
            });
        }
        for flash in FLASHES {
            if age == flash {
                operations.push(EffectOperation::ScreenOverlay(OverlayRamp::Rise {
                    updates: NonZeroU8::new(2).context("DEADSEF flash rise is zero")?,
                }));
            }
            if age == flash + 2 {
                operations.push(EffectOperation::ScreenOverlay(OverlayRamp::Reverse {
                    updates: NonZeroU8::new(6).context("DEADSEF flash fade is zero")?,
                }));
            }
        }
        if (EMIT_AGE..EMIT_END).contains(&age) {
            self.emit(context, source, age, &mut operations);
        }
        // Every earlier fracture draw has moved the line center by native Z -30.
        let center = source - IVec3::new(0, 0, 30 * age.saturating_sub(FRACTURE_AGE) as i32);
        for line in &self.lines {
            let local = age - line.birth;
            operations.push(line_mesh(line, local, center));
        }
        self.lines.retain(|line| age + 1 - line.birth < LINE_TICKS);
        if age == SNAPSHOT_AGE {
            operations.push(EffectOperation::LeaseActors {
                kind: ActorLeaseKind::Hide,
                lease: ActorLease {
                    selection: StageSelection::Index(BODY_ACTOR),
                    coincident: StageCoincident::Exclude,
                    ticks: CAMERA_TICKS - SNAPSHOT_AGE as u16,
                },
            });
        }
        if age == FRACTURE_AGE {
            // The snapshot reads the pose that actor 4 holds on age 199.
            operations.push(EffectOperation::Shards(ShardRecipe {
                geometry: BODY,
                texture: Some(BODY_TEXTURE),
                actor: BODY_ACTOR,
                ticks: FRACTURE_TICKS,
                pose: ShardPose::Birth,
                mix: Vec3::ONE,
                path: &FRACTURE,
            }));
        }
        if age == WHITEOUT_AGE {
            operations.push(EffectOperation::ScreenWhiteout {
                updates: NonZeroU8::new(60).context("DEADSEF whiteout duration is zero")?,
            });
        }
        let mut effect = context.branch(None, 0);
        effect.start_all(operations)?;
        if age == RETURN_AGE {
            for recipient in 0..context.recipients {
                context
                    .branch(Some(recipient), 0)
                    .start(EffectOperation::ReleaseRecipient)?;
            }
            return Ok(Flow::Return);
        }
        Ok(Flow::Running)
    }
}

impl Deadsef {
    /// Runs both emitters for an owner age and starts the rings they birth.
    fn emit(
        &mut self,
        context: &mut EffectContext,
        source: IVec3,
        age: u32,
        operations: &mut Vec<EffectOperation>,
    ) {
        self.line_sum += 160;
        while self.line_sum > 255 {
            self.line_sum -= 256;
            self.phase += 0x400 + (rand15(&mut context.random) & 0x7ff);
            let scale = (rand15(&mut context.random) & 0x3ff) + 0x400;
            let offset = -(rand_mod(&mut context.random, 200) + 100);
            self.lines.push(Line {
                birth: age,
                angle: word(self.phase),
                scale,
                offset,
            });
        }
        self.ring_sum += 128;
        while self.ring_sum > 255 {
            self.ring_sum -= 256;
            let offset = IVec3::new(
                centered(&mut context.random, 1600),
                centered(&mut context.random, 1600),
                centered(&mut context.random, 1600),
            );
            let base = rand15(&mut context.random) & 0x7ff;
            operations.push(ring(source + offset, base));
        }
    }
}

/// Returns the operations of owner age 0.
fn start(source: IVec3) -> Result<Vec<EffectOperation>> {
    let party = |ticks: u16| ActorLease {
        selection: StageSelection::Group(ActorGroup::Party),
        coincident: StageCoincident::Exclude,
        ticks,
    };
    Ok(vec![
        EffectOperation::CaptureFrame(FrameRecipe {
            slot: FrameSlot(WORLD),
            origin: EffectAnchor::source(PointSelection::Attachment(0)),
            // The world-axis mask zero moves the origin to the world origin.
            axes: Vec3::ZERO,
            heading: FrameHeading::Direction(Vec3::Z),
            offset: Vec3::ZERO,
            reach: None,
            floor: false,
        }),
        EffectOperation::WordCamera(
            CameraProgramSource {
                commands: CAMERA,
                anchor: EffectAnchor::frame(WORLD, world_float(source)),
                follow: false,
                ticks: CAMERA_TICKS,
            }
            .load()?,
        ),
        // The group's second sound, 0x2db, has no data in the sound atlas.
        EffectOperation::Sound {
            voice: SoundVoice::Group,
            recipe: SoundRecipe::center(START_SOUND),
        },
        EffectOperation::LeaseActors {
            kind: ActorLeaseKind::Hide,
            lease: party(CAMERA_TICKS),
        },
        // The original never clears the party's hold bit; the battle ends first.
        EffectOperation::LeaseActors {
            kind: ActorLeaseKind::HidePointer,
            lease: party(CAMERA_TICKS),
        },
        EffectOperation::LeaseActors {
            kind: ActorLeaseKind::FreezeStatus,
            lease: party(RETURN_AGE as u16 + 1),
        },
        // The hold lasts through the snapshot on age 200, which reads the age-199 pose.
        EffectOperation::LeaseActors {
            kind: ActorLeaseKind::HoldMotion,
            lease: ActorLease {
                selection: StageSelection::Index(BODY_ACTOR),
                coincident: StageCoincident::Exclude,
                ticks: FRACTURE_AGE as u16 + 1,
            },
        },
        EffectOperation::ActorFade {
            actors: FadeActors::Index(BODY_ACTOR),
            fade: ActorFadeRecipe {
                writes: Cow::Owned(
                    (0..=SNAPSHOT_AGE as i32)
                        .map(|age| {
                            let half = ((Trig::F32RoundMasked
                                .sin(Angle(age * 0x3000 / 200 + 0xc00)))
                            .0 + 0x1000)
                                / 2;
                            FadeWrite::Set(Q12(0x800).mul(half) as i16)
                        })
                        .collect(),
                ),
                color: Vec3::ONE,
            },
        },
        EffectOperation::ArenaFade {
            recipe: ArenaFadeRecipe {
                // Stage fade f weighs (f >> 4) / 255; the fade rises over ten frames and holds.
                samples: Cow::Owned(
                    (0..u32::from(CAMERA_TICKS))
                        .map(|age| color::stage_weight((age.min(10) * STAGE_FADE / 10) as i32))
                        .collect(),
                ),
                color: Vec3::ZERO,
            },
            target: ArenaTarget::Mix,
        },
    ])
}

/// Returns a line child's one-frame mesh for its local age at the line center `center`.
fn line_mesh(line: &Line, age: u32, center: IVec3) -> EffectOperation {
    let age = age as i32;
    let control = match age {
        0..=19 => 0x1000 - Q12::ratio(age, 20).0,
        20..=24 => 0,
        _ => Q12::ratio(age - 25, 20).0,
    };
    let rotation = euler_yxz(IVec3::new(0, 0, line.angle));
    let light = color::inverse_level(control);
    EffectOperation::Mesh(MeshRecipe {
        mesh: LINE,
        anchor: EffectAnchor::frame(WORLD, world_float(center)),
        motion: Some(MeshMotion::Camera),
        animation: MeshAnimation::Samples(
            vec![MeshSample {
                transform: Transform {
                    // The local Y translation applies before the Z turn.
                    translation: rotation * at(0, line.offset, 0),
                    rotation,
                    scale: Vec3::new(Q12(line.scale).to_f32(), 1.0, 1.0),
                },
                display_mix: Vec4::new(light, light, light, 1.0),
                ..MeshSample::IDENTITY
            }]
            .into(),
        ),
        ..MeshRecipe::DEFAULT
    })
}

/// Returns a ring child at native point `point` with Q12 base scale `base`.
fn ring(point: IVec3, base: i32) -> EffectOperation {
    // Eased progress: sin(2048 / 4) = 2896 on age 1, 4096 - 2896 = 1200 on age 3.
    let scales = [0, Q12(base).mul(2896), base, base - Q12(base).mul(1200)];
    EffectOperation::Mesh(MeshRecipe {
        mesh: CIRCLE,
        anchor: EffectAnchor::frame(WORLD, world_float(point)),
        motion: Some(MeshMotion::Camera),
        animation: MeshAnimation::Samples(
            scales
                .iter()
                .map(|scale| MeshSample {
                    transform: Transform::from_scale(Vec3::splat(Q12(*scale).to_f32())),
                    ..MeshSample::IDENTITY
                })
                .collect(),
        ),
        ..MeshRecipe::DEFAULT
    })
}

/// Moves the fracture faces by their delayed native rules.
#[derive(Debug)]
struct Fracture;

/// Supplies the fracture path.
static FRACTURE: Fracture = Fracture;

impl ShardPath for Fracture {
    fn start(&self, shards: &mut [Shard], random: &mut SmallRng) -> Result<()> {
        for shard in shards {
            let jitter = rand_mod(random, 200);
            // values[0] is the delay, values[1] the Z velocity.
            shard.values = [
                (shard.centroid.z + 3700 + jitter) * 450 / 3700,
                -rand_mod(random, 5),
            ];
        }
        Ok(())
    }

    fn update(&self, shards: &mut [Shard], age: u16) -> Result<IVec3> {
        for shard in shards {
            let t = i32::from(age) - shard.values[0];
            match t {
                0..=39 => {
                    let velocity = Q12(0xf00).mul(shard.values[1]) - 5;
                    shard.values[1] = velocity;
                    shard.centroid.z += velocity;
                    for corner in &mut shard.corners {
                        corner.x = Q12(corner.x).mul(0xf00);
                        corner.y = Q12(corner.y).mul(0xf00);
                    }
                    shard.corners[0].z += 20;
                    shard.corners[2].z -= 20;
                    shard.mix = Q12::ratio(t, 40).0;
                }
                40..=59 => shard.centroid.z -= 500,
                60 => shard.corners = [IVec3::ZERO; 4],
                _ => {}
            }
        }
        // The root moves by native Z -30 after each draw.
        Ok(IVec3::new(0, 0, -30 * i32::from(age)))
    }
}
