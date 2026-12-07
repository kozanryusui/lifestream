//! Defines LASBOSS1, Stigma's light, lasers, plasma and smoke under a fixed camera program.
//!
//! Stigma plays [`LASBOSS1`](crate::enemy::lasboss1::LASBOSS1). [`Lasboss1`] runs a single
//! 200-update owner. It saves the acting enemy's attachment selector 15 as the native source point on
//! age 0; every child copies that point at birth and does not follow the actor. Several children use
//! fixed native battle coordinates instead, so the definition places them in a world-axis frame at
//! the world origin.
//!
//! # Owner timeline
//!
//! | Owner age | Operations |
//! | --- | --- |
//! | 0 | Starts the camera program, the camera shake and the `LIGHT_1` mesh; plays sound `0x13d` on channel 1. |
//! | 0..=39 | Starts a `SMOKE2` orbit sprite. |
//! | 40..=69 | Starts two `SMOKE2` orbit sprites with a larger radius and scale. |
//! | 70 | Starts the 60-update color overlay and the `SENKOU` mesh; plays sound `0x182` on channel 1 and `0x241` on channel 2. |
//! | 110 | Starts the 20-update `LEZER_1` mesh, which starts a smoke emitter on each of its first 15 updates. |
//! | 130 | Plays sound `0x13e` on channel 3. |
//! | 130..=189 | Starts three `SMOKE1` sprites; starts a `PLAZMA_1` sprite with probability 1/2; on multiples of ten starts two `LEZER_2` meshes. Ages 170..=189 lower the `LEZER_2` cross scale by 600. |
//! | 180 | Reveals every result. |
//! | 199 | Stops channel 1 and returns; children and the camera program finish on their own clocks. |
//!
//! # Children
//!
//! `S` is the native source point; `r` is a random value in `0..0x8000`.
//! Q12 scales divide by `0x1000`.
//!
//! | Child | Lifetime | Rule |
//! | --- | --- | --- |
//! | `LIGHT_1` | 110 | Camera-axis mesh at `S`, moved 400 native units toward the camera. Q12 scale `80 * age` up to age 70, then `5600 - 40 * (age - 70)`. Ages 0..=59 start two `HIKARI1` sprites and, with probability 1/4, a `PLAZMA_1` and a `PLAZMA_2` sprite. |
//! | `HIKARI1` | 10 | Group 0 at Q12 `0x1000`. The velocity `v` is `Rz(0) * Ry(b) * Rx(a)` applied to native `(0, 0, -300)`, truncated, with `a, b = r % 1600 - 800`. It starts at `S - 10 v` and moves by `v` after each draw, so it reaches `S` after ten updates. |
//! | `PLAZMA_1` | 4 | Groups 0..=3 at Q12 `0x3000`, rolled in the camera plane by native angle `c`. Light births sit at `S + (cos t, sin t, 0) * (trunc(scale / 5) + 200)` with `t = r & 0xfff` and `c = r % 800 + 0x670`. Owner births sit at native `(1000, S.y - 500 + r % 1000, r % 4000 - 2000)` with `c = (r & 0x3ff) - 0x600`. |
//! | `PLAZMA_2` | 8 | Groups 0..=7 at Q12 `0x2000`, at the light birth point of its `PLAZMA_1` pair. |
//! | `SMOKE2` | 7 | Groups 0..=6. Center `(S.x, -400, S.z)`, Y velocity `-50`, turn `(r & 0x7ff) - 0x400`; radius `r % 1000 + 500` at Q12 `0x3000` early, `r % 3000 + 1000` at Q12 `0x4000` late. Draws at `center + (sin(turn) * radius >> 12, 0, cos(turn) * radius >> 12)`, then center Y adds the velocity, the turn adds `-64`, the radius `40` and the velocity `-40`. |
//! | `SENKOU` | 60 | World mesh at `S`, native Euler `(age << 8, age << 8, 0)`, Q12 scale `0x6000`. |
//! | `LEZER_1` | 20 | World mesh at `S`, native Euler `(0x400, 0x800, 0)`, Q12 axis scales `(0x1800, 0x640 * age, 0x1800)`. Age `k < 15` starts a ten-update emitter at native `(2000, 0, S.z + 800 k)`. |
//! | Emitter | 10 | Even ages start a `SMOKE1` sprite at `(2000, -(r % 400), z - 400 + r % 800)` with native velocity `(100, -400, -400 - r % 200)`. |
//! | `LEZER_2` | 10 | World mesh at `S` and at `S` with native Z `-0x1b53`, same Euler, Q12 axis scales `(w, 0x5000, w)` with the shared cross scale `w`, which starts at `0x3000`. Native Z adds `0x2ba` after each draw. |
//! | `SMOKE1` | 6 | Owner births at native `(1600 + r % 600, -(r % 400), r % 4000 - 1000)` with velocity `(0, -200, 400 + r % 100)`. Ages 0..=1 draw `SMOKE1` groups 0..=1, ages 2..=5 draw `SMOKE1B` groups 0..=3, at Q12 `0x2000`. After each draw the point adds the velocity and the Y velocity adds `-50`. |
//! | Overlay | 60 | Adds RGB `((60 - a) * 4, max(0, (60 - 3a) * 4), max(0, (60 - 3a) * 4))` to the screen. |
//! | Shake | 70 | Amplitude `m = age + 1`; adds native `trunc(-m / 2) + (age & 1) * m` to the eye Y and the focus Y. |
//!
//! The `LEZER_2` pairs start at ages 130, 140, .., 180. Each tick lowers the
//! cross scale before the meshes draw, so a mesh drawn on owner age `f`
//! uses `w = 0x3000 - 600 * clamp(f - 169, 0, 20)`.
//!
//! # Camera
//!
//! The camera program publishes native battle coordinates without an effect
//! transform. The eye lane decodes before the focus lane on each update.
//!
//! | Ages | Focus | Eye |
//! | --- | --- | --- |
//! | 0..=39 | `(0, -1000, -1000)` | `(0, -2000, 6000)` |
//! | 40..=84 | Holds. | `(4000, -2000, 12000)` |
//! | 85..=94 | Moves linearly to `(0, -1000, 2000)`. | Moves toward `(8000, -1000, 6000)` while its distance from the focus changes linearly. |
//! | 95..=128 | Holds. | Holds. |
//! | 129..=208 | `(0, -500, 1000)` | `(8000, -1000, 1000)` |
//!
//! # Materials
//!
//! `LIGHT_1` and `SENKOU` use descriptor flags `0x00b1` (additive). `LEZER_1`
//! and `LEZER_2` use flags `0x00b6`, which keep each loaded material's blend;
//! their RSD files load from the battle root with `EX` from
//! `special/lasboss1`. Every mesh draws with tint zero, which keeps the source
//! colors. The sprite descriptors draw additively. `HIKARI1` and
//! `PLAZMA_2` draw opaque packets `0x2c`; the others draw semitransparent
//! packets `0x2e`. Palette rows are each table's packed palette `>> 6` minus
//! the texture's palette origin: `SMOKE3` holds rows 485 and 486, the other
//! textures hold a single row. `SMOKE1.SPT` addresses row 484, which on the
//! PlayStation holds the `SMOKE2` texture's palette; it differs from the
//! `SMOKE1` row 483 only in entry 15, which the `SMOKE1` image does not use,
//! so the definition binds the `SMOKE1` row. `PLAZMA_2` palette entry 0 is
//! opaque near-black, so its opaque quads show black backgrounds.
//!
//! Native `(x, y, z)` converts to Bevy `(x, -y, -z) * 0.01`.
//!
//! # Differences
//!
//! - The original keeps the `LEZER_2` cross scale and the shake amplitude in
//!   shared words that a later cast resets for live children too. Lifestream
//!   derives both from the owner age of each cast (shared-state side effect
//!   between casts).
//! - The original's children run on the update of their birth only when the
//!   callback pool gives them a slot after their parent; a lower free slot
//!   delays the first draw by an update, and a full pool drops the child.
//!   Lifestream starts every child on its birth update (callback-pool side
//!   effect).

use crate::native::{native, word, world_float};
use crate::random::rand15;
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, QuadSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        CameraCommand, CameraLift, CameraMotion, CameraProgramSource, CameraRecipe, EffectAnchor,
        EffectOperation, FrameHeading, FrameRecipe, FrameSlot, LockRelease, MeshAnimation,
        MeshAssetId, MeshMotion, MeshRecipe, MeshSample, ParticleDistribution, ParticleIntegrator,
        ParticleRecipe, PointSelection, ScreenOrigin, SoundRecipe, SoundVoice, SpriteAngle,
        SpriteAssetId, SpriteChoice, SpritePlayback, SpriteRecipe, SpriteRotation, SpriteScale,
        VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_types::SoundChannel;
use rand::RngExt;
use std::{ops::Range, sync::Arc};

const LIGHT_SOUND: u16 = 0x13d;
const SENKOU_SOUND: u16 = 0x182;
const SENKOU_SECOND_SOUND: u16 = 0x241;
const CLOSING_SOUND: u16 = 0x13e;

/// Declares LASBOSS1's meshes, overlay quad, sprite banks and dispatch entry.
pub(crate) static LASBOSS1: EffectScript = EffectScript {
    name: "lasboss1",
    assets: &[
        // Native descriptor multipliers precede world-unit conversion.
        EffectAsset::Mesh(MeshSource {
            scale: 50.0,
            texture_directory: Some("ff7/data/battle/special/lasboss1"),
            ..MeshSource::new(LEZER_1.0, "ff7/data/battle/lezer_1.rsd", MeshBlend::Source)
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            texture_directory: Some("ff7/data/battle/special/lasboss1"),
            ..MeshSource::new(LEZER_2.0, "ff7/data/battle/lezer_2.rsd", MeshBlend::Source)
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(
                LIGHT.0,
                "ff7/data/battle/special/lasboss1/light_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 50.0,
            ..MeshSource::new(
                SENKOU.0,
                "ff7/data/battle/special/lasboss1/senkou.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Quad(QuadSource::viewport(OVERLAY, EffectBlend::Additive)),
        // Packed palette 0x7988 gives row 486 - 485 = 1 of `SMOKE3`.
        sprite(
            HIKARI,
            "ff7/data/battle/special/lasboss1/hikari1.s",
            "ff7/data/battle/smoke3.tex",
            1,
            HIKARI_PALETTE,
            EffectBlend::Opaque,
        ),
        sprite(
            PLAZMA_1,
            "ff7/data/battle/plazma_1.s",
            "ff7/data/battle/plazma_1.tex",
            4,
            0,
            EffectBlend::Additive,
        ),
        sprite(
            PLAZMA_2,
            "ff7/data/battle/plazma_2.s",
            "ff7/data/battle/plazma_2.tex",
            8,
            0,
            EffectBlend::Opaque,
        ),
        // Packed palette 0x7948 gives row 485 - 485 = 0 of `SMOKE3`.
        sprite(
            SMOKE2,
            "ff7/data/battle/special/lasboss1/smoke2.s",
            "ff7/data/battle/smoke3.tex",
            7,
            0,
            EffectBlend::Additive,
        ),
        sprite(
            SMOKE1,
            "ff7/data/battle/special/lasboss1/smoke1.s",
            "ff7/data/battle/smoke1.tex",
            2,
            0,
            EffectBlend::Additive,
        ),
        sprite(
            SMOKE1B,
            "ff7/data/battle/smoke1b.s",
            "ff7/data/battle/smoke2.tex",
            4,
            0,
            EffectBlend::Additive,
        ),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Declares the sprite table at VFS path `table`, displaying its first `groups` groups in order.
const fn sprite(
    asset: SpriteAssetId,
    table: &'static str,
    texture: &'static str,
    groups: usize,
    palette: u8,
    blend: EffectBlend,
) -> EffectAsset {
    EffectAsset::Sprite(SpriteSource {
        palette,
        ..SpriteSource::new(
            asset.0,
            table,
            SpriteTextures::Single(texture),
            SpriteFrames::Range {
                start: 0,
                end: groups,
            },
            blend,
        )
    })
}

/// Plays the owner timeline and simulates its integer child paths.
#[derive(Clone)]
struct Lasboss1 {
    /// Native source point saved on age 0.
    source: Option<IVec3>,
    /// `SMOKE1B` continuations as owner age, native start point and native path.
    pending: Vec<(u32, IVec3, Arc<[Vec3]>)>,
}

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: Lasboss1 = Lasboss1 {
    source: None,
    pending: Vec::new(),
};

/// Identifies the world-axis frame at the world origin.
const WORLD: usize = 0;

/// Identifies the `LEZER_1` mesh.
const LEZER_1: MeshAssetId = MeshAssetId(0);
/// Identifies the `LEZER_2` mesh.
const LEZER_2: MeshAssetId = MeshAssetId(1);
/// Identifies the `LIGHT_1` mesh.
const LIGHT: MeshAssetId = MeshAssetId(2);
/// Identifies the `SENKOU` mesh.
const SENKOU: MeshAssetId = MeshAssetId(3);
/// Identifies the overlay quad.
const OVERLAY: MeshAssetId = MeshAssetId(4);

/// Identifies the `HIKARI1` bank.
const HIKARI: SpriteAssetId = SpriteAssetId(0);
/// Identifies the `PLAZMA_1` bank.
const PLAZMA_1: SpriteAssetId = SpriteAssetId(1);
/// Identifies the `PLAZMA_2` bank.
const PLAZMA_2: SpriteAssetId = SpriteAssetId(2);
/// Identifies the `SMOKE2` bank.
const SMOKE2: SpriteAssetId = SpriteAssetId(3);
/// Identifies the `SMOKE1` bank.
const SMOKE1: SpriteAssetId = SpriteAssetId(4);
/// Identifies the `SMOKE1B` bank.
const SMOKE1B: SpriteAssetId = SpriteAssetId(5);

/// Selects the `HIKARI1` palette row of `SMOKE3`.
const HIKARI_PALETTE: u8 = 1;

/// Defines the owner age that stops channel 1 and returns.
const RETURN_AGE: u32 = 199;
/// Defines the owner age that reveals every result.
const RESULT_AGE: u32 = 180;
/// Defines the owner age that starts `SENKOU` and the overlay.
const SENKOU_AGE: u32 = 70;
/// Defines the owner age that starts `LEZER_1`.
const LEZER_1_AGE: u32 = 110;
/// Defines the first owner age of the late births.
const LATE_AGE: u32 = 130;
/// Defines the owner age after the last late birth.
const LATE_END: u32 = 190;

/// Defines the `LIGHT_1` lifetime in battle frames.
const LIGHT_TICKS: u32 = 110;
/// Defines the `LIGHT_1` ages that start `HIKARI1` and plasma sprites.
const LIGHT_BIRTHS: u32 = 60;
/// Defines the `LEZER_1` ages that start a smoke emitter.
const EMITTERS: u32 = 15;
/// Defines the emitter lifetime in battle frames.
const EMITTER_TICKS: u32 = 10;

/// Defines the `LEZER_1` and `LEZER_2` native Euler angles.
const LEZER_ANGLES: IVec3 = IVec3::new(0x400, 0x800, 0);

/// Converts native battle coordinates to Bevy world units: `(x, -y, -z) * 0.01`.
const fn at(x: i32, y: i32, z: i32) -> Vec3 {
    Vec3::new(
        x as f32 * BATTLE_SCALE,
        -(y as f32) * BATTLE_SCALE,
        -(z as f32) * BATTLE_SCALE,
    )
}

/// Defines the camera program in native battle coordinates converted to Bevy world units.
///
/// The program anchors at the world-origin frame. The eye's distance motion
/// reads the focus lane's pending linear endpoint at setup.
static CAMERA: CameraProgramSource = CameraProgramSource {
    anchor: EffectAnchor::frame(WORLD, Vec3::ZERO),
    follow: false,
    ticks: 210,
    commands: &[
        CameraCommand::focus(CameraMotion::Set(at(0, -1000, -1000))),
        CameraCommand::eye(CameraMotion::Set(at(0, -2000, 6000))),
        CameraCommand::focus(CameraMotion::Hold(40)),
        CameraCommand::eye(CameraMotion::Hold(40)),
        CameraCommand::eye(CameraMotion::Set(at(4000, -2000, 12000))),
        CameraCommand::focus(CameraMotion::Hold(30)),
        CameraCommand::eye(CameraMotion::Hold(30)),
        CameraCommand::focus(CameraMotion::Hold(15)),
        CameraCommand::eye(CameraMotion::Hold(15)),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 10,
            target: at(0, -1000, 2000),
        }),
        CameraCommand::eye(CameraMotion::Distance {
            ticks: 10,
            target: at(8000, -1000, 6000),
        }),
        CameraCommand::focus(CameraMotion::Hold(15)),
        CameraCommand::eye(CameraMotion::Hold(15)),
        CameraCommand::focus(CameraMotion::Hold(19)),
        CameraCommand::eye(CameraMotion::Hold(19)),
        CameraCommand::focus(CameraMotion::Set(at(0, -500, 1000))),
        CameraCommand::eye(CameraMotion::Set(at(8000, -1000, 1000))),
        CameraCommand::focus(CameraMotion::Hold(80)),
        CameraCommand::eye(CameraMotion::Hold(80)),
        CameraCommand::End,
    ],
};

impl EffectBehavior for Lasboss1 {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            let position = context
                .source
                .as_ref()
                // Selector 15, not selector 0: on Bizarro Sephiroth selector 0
                // names a higher model point, and Stigma then aims above the party.
                .and_then(|source| source.attachments.get(15).cloned().flatten())
                .context("LASBOSS1 requires the acting enemy's attachment selector 15")?;
            self.source = Some(native(position));
        }
        let source = self.source.context("LASBOSS1 source point is missing")?;
        let mut operations = Vec::new();
        if age < LIGHT_BIRTHS {
            self.light_births(context, source, age, &mut operations);
        }
        if age < 40 {
            operations.push(orbit(context, source, 500..1500, 3.0));
        } else if age < SENKOU_AGE {
            for _ in 0..2 {
                operations.push(orbit(context, source, 1000..4000, 4.0));
            }
        }
        if (LATE_AGE..LATE_END).contains(&age) {
            if age.is_multiple_of(10) {
                operations.push(lezer_2(source, age));
                operations.push(lezer_2(source - IVec3::new(0, 0, 0x1b53), age));
            }
            if context.random.random_range(0..2) == 0 {
                let point = IVec3::new(
                    1000,
                    source.y - 500 + context.random.random_range(0..1000),
                    context.random.random_range(0..4000) - 2000,
                );
                let roll = (rand15(&mut context.random) & 0x3ff) - 0x600;
                operations.push(plazma_1(point, roll));
            }
            for _ in 0..3 {
                let point = IVec3::new(
                    1600 + context.random.random_range(0..600),
                    -context.random.random_range(0..400),
                    context.random.random_range(0..4000) - 1000,
                );
                let velocity = IVec3::new(0, -200, 400 + context.random.random_range(0..100));
                self.smoke(point, velocity, age, &mut operations);
            }
        }
        // Emitter `k` starts on `LEZER_1` age `k` and births on its even ages.
        for emitter in 0..EMITTERS {
            let Some(local) = age.checked_sub(LEZER_1_AGE + emitter) else {
                continue;
            };
            if local < EMITTER_TICKS && local % 2 == 0 {
                let z = source.z + 800 * emitter as i32;
                let point = IVec3::new(
                    2000,
                    -context.random.random_range(0..400),
                    z - 400 + context.random.random_range(0..800),
                );
                let velocity = IVec3::new(100, -400, -400 - context.random.random_range(0..200));
                self.smoke(point, velocity, age, &mut operations);
            }
        }
        let continuations: Vec<_> = self
            .pending
            .iter()
            .filter(|(due, _, _)| *due == age)
            .map(|(_, start, path)| particle(SMOKE1B, *start, path.clone(), 2.0, 0.0))
            .collect();
        operations.extend(continuations);
        self.pending.retain(|(due, _, _)| *due > age);

        let mut effect = context.branch(None, 0);
        if age == 0 {
            // The battle lock ends when the owner returns.
            effect.start(EffectOperation::LockBattle(LockRelease::Ticks(
                RETURN_AGE as u16,
            )))?;
            effect.start(EffectOperation::CaptureFrame(FrameRecipe {
                slot: FrameSlot(WORLD),
                origin: EffectAnchor::source(PointSelection::Attachment(0)),
                // The world-axis mask zero moves the origin to the world origin.
                axes: Vec3::ZERO,
                heading: FrameHeading::Direction(Vec3::Z),
                offset: Vec3::ZERO,
                reach: None,
                floor: false,
            }))?;
            effect.start(EffectOperation::WordCamera(CAMERA.load()?))?;
            effect.start(EffectOperation::Camera(CameraRecipe::lift(
                (0..70).map(|age: i32| {
                    let amplitude = age + 1;
                    let offset = -amplitude / 2 + (age & 1) * amplitude;
                    -(offset as f32) * BATTLE_SCALE
                }),
                CameraLift::View,
            )))?;
            effect.start(EffectOperation::Mesh(light(source)))?;
            effect.start(EffectOperation::sound(SoundRecipe::center(LIGHT_SOUND)))?;
        }
        if age == SENKOU_AGE {
            effect.start(EffectOperation::Mesh(overlay()))?;
            effect.start(EffectOperation::Mesh(senkou(source)))?;
            effect.start(EffectOperation::sound(SoundRecipe::center(SENKOU_SOUND)))?;
            effect.start(EffectOperation::Sound {
                voice: SoundVoice::Channel(SoundChannel::Channel2),
                recipe: SoundRecipe::center(SENKOU_SECOND_SOUND),
            })?;
        }
        if age == LEZER_1_AGE {
            effect.start(EffectOperation::Mesh(lezer_1(source)))?;
        }
        if age == LATE_AGE {
            effect.start(EffectOperation::Sound {
                voice: SoundVoice::Channel(SoundChannel::Channel3),
                recipe: SoundRecipe::center(CLOSING_SOUND),
            })?;
        }
        effect.start_all(operations)?;
        if age == RESULT_AGE {
            context.reveal_recipients()?;
        }
        if age >= RETURN_AGE {
            context
                .branch(None, 0)
                .start(EffectOperation::StopSound(SoundChannel::Channel1))?;
            return Ok(Flow::Return);
        }
        Ok(Flow::Running)
    }
}

impl Lasboss1 {
    /// Starts the `HIKARI1` pair and the optional plasma pair of `LIGHT_1` age `age`.
    fn light_births(
        &mut self,
        context: &mut EffectContext,
        source: IVec3,
        age: u32,
        operations: &mut Vec<EffectOperation>,
    ) {
        for _ in 0..2 {
            let first = Angle(context.random.random_range(0..1600) - 800).radians();
            let second = Angle(context.random.random_range(0..1600) - 800).radians();
            // Native column vectors turn about X first, then Y; the float result truncates.
            let turned =
                Quat::from_euler(EulerRot::ZYX, 0.0, second, first) * Vec3::new(0.0, 0.0, -300.0);
            let velocity = turned.trunc().as_ivec3();
            let start = source - velocity * 10;
            let path: Arc<[Vec3]> = (0..10).map(|step| world_float(velocity * step)).collect();
            operations.push(EffectOperation::ParticleBurst(ParticleRecipe {
                sprite: SpriteRecipe {
                    playback: SpritePlayback::Hold {
                        frame: SpriteChoice::Fixed(0),
                        ticks: 10,
                    },
                    ..sprite_recipe(HIKARI, start, 1.0, 0.0)
                },
                integrator: ParticleIntegrator::Path(path),
                ..still()
            }));
        }
        if context.random.random_range(0..4) == 0 {
            let turn = context.random.random_range(0..0x1000);
            // The light's Q12 scale on ages 0..=59 is 80 * age.
            let radius = (80 * age as i32) / 5 + 200;
            let point = IVec3::new(
                source.x + Trig::F32RoundShifted.cos(Angle(turn)).mul(radius),
                source.y + Trig::F32Round.sin(Angle(turn)).mul(radius),
                source.z,
            );
            let roll = context.random.random_range(0..800) + 0x670;
            operations.push(plazma_1(point, roll));
            operations.push(EffectOperation::ParticleBurst(ParticleRecipe {
                sprite: sprite_recipe(PLAZMA_2, point, 2.0, 0.0),
                ..still()
            }));
        }
    }

    /// Starts a `SMOKE1` sprite on owner age `age` and queues its `SMOKE1B` continuation.
    fn smoke(
        &mut self,
        point: IVec3,
        velocity: IVec3,
        age: u32,
        operations: &mut Vec<EffectOperation>,
    ) {
        let mut position = point;
        let mut velocity = velocity;
        let mut points = Vec::with_capacity(6);
        for _ in 0..6 {
            points.push(position);
            position += velocity;
            velocity.y -= 50;
        }
        let path = |range: Range<usize>| -> Arc<[Vec3]> {
            points[range.clone()]
                .iter()
                .map(|step| world_float(step - points[range.start]))
                .collect()
        };
        operations.push(particle(SMOKE1, points[0], path(0..2), 2.0, 0.0));
        self.pending.push((age + 2, points[2], path(2..6)));
    }
}

/// Returns the sprite placement of `asset` at native point `point` with Q12 scale `scale` and camera-plane roll `roll` in radians.
fn sprite_recipe(asset: SpriteAssetId, point: IVec3, scale: f32, roll: f32) -> SpriteRecipe {
    SpriteRecipe {
        anchor: EffectAnchor::frame(WORLD, world_float(point)).unshifted(),
        scale: SpriteScale::uniform(scale),
        rotation: SpriteRotation {
            phase: SpriteAngle::Fixed { angle: roll },
            speed: 0.0,
        },
        palettes: SpriteChoice::Fixed(if asset == HIKARI { HIKARI_PALETTE } else { 0 }),
        assets: SpriteChoice::Fixed(asset),
        ..SpriteRecipe::DEFAULT
    }
}

/// Returns a single stationary particle without a sprite.
fn still() -> ParticleRecipe {
    ParticleRecipe {
        count: 1,
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: Vec3::ZERO },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        ..ParticleRecipe::DEFAULT
    }
}

/// Returns a sprite of `asset` playing its groups along `path`, given in Bevy world offsets from `start`.
fn particle(
    asset: SpriteAssetId,
    start: IVec3,
    path: Arc<[Vec3]>,
    scale: f32,
    roll: f32,
) -> EffectOperation {
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: sprite_recipe(asset, start, scale, roll),
        integrator: ParticleIntegrator::Path(path),
        ..still()
    })
}

/// Returns a `PLAZMA_1` sprite at native point `point`, rolled by native angle `roll`.
fn plazma_1(point: IVec3, roll: i32) -> EffectOperation {
    // A native roll about the camera's forward axis reverses with the Y/Z flip.
    let roll = -Angle(roll).radians();
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: sprite_recipe(PLAZMA_1, point, 3.0, roll),
        ..still()
    })
}

/// Returns a `SMOKE2` orbit sprite around the source with a radius in `radius` and scale `scale`.
fn orbit(
    context: &mut EffectContext,
    source: IVec3,
    radius: Range<i32>,
    scale: f32,
) -> EffectOperation {
    let mut turn = (rand15(&mut context.random) & 0x7ff) - 0x400;
    let mut radius = context.random.random_range(radius);
    let mut height = -400;
    let mut velocity = -50;
    let mut points = Vec::with_capacity(7);
    for _ in 0..7 {
        // Products shift right by 12, rounding toward negative infinity.
        points.push(IVec3::new(
            source.x + (Trig::F32Round.sin(Angle(turn)).mul(radius)),
            height,
            source.z + (Trig::F32RoundShifted.cos(Angle(turn)).mul(radius)),
        ));
        height += velocity;
        turn -= 64;
        radius += 40;
        velocity -= 40;
    }
    let path: Arc<[Vec3]> = points
        .iter()
        .map(|point| world_float(point - points[0]))
        .collect();
    particle(SMOKE2, points[0], path, scale, 0.0)
}

/// Returns the `LIGHT_1` mesh in camera axes at the source.
fn light(source: IVec3) -> MeshRecipe {
    let samples: Arc<[MeshSample]> = (0..LIGHT_TICKS as i32)
        .map(|age| {
            let scale = if age <= 70 {
                80 * age
            } else {
                5600 - 40 * (age - 70)
            };
            MeshSample {
                transform: Transform::from_scale(Vec3::splat(Q12(scale).to_f32())),
                // Native radial -400 moves 4 Bevy units toward the camera.
                radial: -4.0,
                ..MeshSample::IDENTITY
            }
        })
        .collect();
    MeshRecipe {
        mesh: LIGHT,
        anchor: EffectAnchor::frame(WORLD, world_float(source)),
        motion: Some(MeshMotion::Camera),
        animation: MeshAnimation::Samples(samples),
        ..MeshRecipe::DEFAULT
    }
}

/// Returns the turning `SENKOU` mesh at the source.
fn senkou(source: IVec3) -> MeshRecipe {
    let samples: Arc<[MeshSample]> = (0..60)
        .map(|age| {
            let angle = word(age << 8);
            MeshSample {
                transform: Transform {
                    rotation: euler_yxz(IVec3::new(angle, angle, 0)),
                    // Native Q12 scale 0x6000 is 6.
                    scale: Vec3::splat(6.0),
                    ..Transform::IDENTITY
                },
                ..MeshSample::IDENTITY
            }
        })
        .collect();
    MeshRecipe {
        mesh: SENKOU,
        anchor: EffectAnchor::frame(WORLD, world_float(source)),
        animation: MeshAnimation::Samples(samples),
        ..MeshRecipe::DEFAULT
    }
}

/// Returns the growing `LEZER_1` mesh at the source.
fn lezer_1(source: IVec3) -> MeshRecipe {
    let samples: Arc<[MeshSample]> = (0..20)
        .map(|age| MeshSample {
            transform: Transform {
                rotation: euler_yxz(LEZER_ANGLES),
                // Native Q12 axis scales (0x1800, 0x640 * age, 0x1800).
                scale: Vec3::new(1.5, Q12(0x640 * age).to_f32(), 1.5),
                ..Transform::IDENTITY
            },
            ..MeshSample::IDENTITY
        })
        .collect();
    MeshRecipe {
        mesh: LEZER_1,
        anchor: EffectAnchor::frame(WORLD, world_float(source)),
        animation: MeshAnimation::Samples(samples),
        ..MeshRecipe::DEFAULT
    }
}

/// Returns a `LEZER_2` mesh born at native point `point` on owner age `birth`.
fn lezer_2(point: IVec3, birth: u32) -> EffectOperation {
    let samples: Arc<[MeshSample]> = (0..10)
        .map(|age| {
            let frame = (birth + age) as i32;
            let cross = 0x3000 - 600 * (frame - 169).clamp(0, 20);
            MeshSample {
                transform: Transform {
                    // Native Z adds 0x2ba per draw; Bevy Z negates it.
                    translation: world_float(IVec3::new(0, 0, 0x2ba * age as i32)),
                    rotation: euler_yxz(LEZER_ANGLES),
                    // Native Q12 axis scales (w, 0x5000, w).
                    scale: Vec3::new(Q12(cross).to_f32(), 5.0, Q12(cross).to_f32()),
                },
                ..MeshSample::IDENTITY
            }
        })
        .collect();
    EffectOperation::Mesh(MeshRecipe {
        mesh: LEZER_2,
        anchor: EffectAnchor::frame(WORLD, world_float(point)),
        animation: MeshAnimation::Samples(samples),
        ..MeshRecipe::DEFAULT
    })
}

/// Returns the 60-update additive color overlay.
fn overlay() -> MeshRecipe {
    let samples: Arc<[MeshSample]> = (0..60)
        .map(|age: i32| {
            let red = (60 - age) * 4;
            let rest = ((60 - 3 * age) * 4).max(0);
            MeshSample {
                display_mix: color::flat_rgb(IVec3::new(red, rest, rest)).extend(1.0),
                ..MeshSample::IDENTITY
            }
        })
        .collect();
    MeshRecipe {
        mesh: OVERLAY,
        motion: Some(MeshMotion::Screen(ScreenOrigin::CENTER)),
        animation: MeshAnimation::Samples(samples),
        ..MeshRecipe::DEFAULT
    }
}
