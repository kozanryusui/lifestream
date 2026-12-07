//! Defines Life2 and Angel Whisper, whose angel appears in a ring of light in a dark arena.
//!
//! [`Life2`] darkens the arena and every actor, grows `LIGHT_1` meshes on the ground, raises
//! `HIKARI` sprites around a center and shows the `ANGELDAT` angel rising
//! from it. The recipient count selects the center and the radius:
//!
//! | Recipients | Center X/Z | Center height and facing | Radius `r` | Sprites per age |
//! | --- | --- | --- | --- | --- |
//! | One | Recipient's first attachment | Recipient's base position | native 700 | 4 |
//! | Several | Recipients' center | Source's base position | native `0x578` | 5 |
//!
//! Angel Whisper (Enemy Skill `0x05`) plays the same tree. With one recipient
//! it selects the descending variant:
//!
//! - The center rises native `0xa00` above the recipient's base position.
//! - The light meshes keep native pitch 0, so they stay upright.
//! - The sprites start native `100..=332` below the center with downward speed `90..=189`.
//! - The angel shows native `0x200` below the center and descends native 30
//!   per frame on ages 30..=43 and 60 after.
//!
//! With several recipients Angel Whisper plays Life2's variant.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Captures the center frame; plays sound `0x1a7`; starts the arena fade and the actor fades; hides the selection pointer of every actor through age 74. |
//! | 12, 15, .., 30 | Starts a `LIGHT_1` mesh at the center for 11 frames. |
//! | 24..=38 | Starts the sprites of the age; they rise from native X/Z `[-r, r - 1]` for 17 frames. |
//! | 29 | Shows the angel at the center with the frame's facing; it rises native 40 per frame on ages 30..=43 and 80 after. |
//! | 38..=56 | Brightens the recipients from black. |
//! | 54 | Hides the angel. |
//! | 60 | Reveals every result. |
//! | 67..=74 | Brightens the other actors from black. |
//! | 75 | Returns; the arena fade and the actor fades end. |
//!
//! The actor fades cover the party and the enemies. The angel shows and hides
//! with its own appear and disappear fades, so the actor fades leave it unchanged.
//! While the effect leaves an actor's fade, a pulsing status changes the
//! darkness of that actor by `0x80` per frame.
//!
//! # Packed color
//!
//! No worker of this effect sets a [packed color](crate#packed-color), so the
//! light meshes mix toward black.

use crate::native::{velocity_vec, world_float};
use lifestream_battle::authoring::color;
use lifestream_battle::authoring::recipe::StageRamp;
use lifestream_fixed::Q12;

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, ModelSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        ActorFadeRecipe, ActorGroup, ActorLease, ActorLeaseKind, AnchorRadial, AnchorSlot,
        ArenaFadeRecipe, ArenaTarget, EffectAnchor, EffectOperation, FadeActors, FadeWrite,
        FrameHeading, FrameRecipe, FrameSlot, MeshAnimation, MeshRecipe, MeshSample, ModelAssetId,
        ModelRecipe, ModelSlot, MotionFacing, MotionPath, MotionPhase, ParticleDistribution,
        ParticleIntegrator, ParticleRecipe, PointSelection, SoundRecipe, SpriteAssetId,
        SpriteChoice, SpriteColor, SpriteRecipe, SpriteScale, StageCoincident, StageSelection,
        VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::borrow::Cow;

/// Declares the angel package, the light sprite bank, the light mesh and the dispatch entry.
pub(crate) static LIFE2: EffectScript = EffectScript {
    name: "aleiz2",
    assets: &[
        EffectAsset::Model(ModelSource {
            asset: ModelAssetId(0),
            prefix: "ff7/data/battle/angeldat",
        }),
        EffectAsset::Sprite(SpriteSource::new(
            LIGHT.0,
            "ff7/data/battle/magic/aleiz/hikari.s",
            SpriteTextures::Single("ff7/data/battle/hikari.tex"),
            // The sprite draws group 0 on each of its 17 ages.
            SpriteFrames::Indices(&[0; SPRITE_TICKS]),
            EffectBlend::Additive,
        )),
        EffectAsset::Mesh(MeshSource {
            // Native descriptor multiplier 100 precedes world-unit conversion.
            scale: 100.0,
            texture_directory: Some("ff7/data/battle"),
            ..MeshSource::new(
                0,
                "ff7/data/battle/magic/aleiz/light_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
    ],
    entries: &EffectScriptEntry::start(&Life2 { whisper: false }),
};

/// Declares Angel Whisper with Life2's assets and the descending single-recipient variant.
pub(crate) static ANGEL_WHISPER: EffectScript = EffectScript {
    name: "angel-whisper",
    assets: LIFE2.assets,
    entries: &EffectScriptEntry::start(&Life2 { whisper: true }),
};

/// Plays the arena and actor fades, the light meshes, the sprites and the angel and reveals every result at age 60.
#[derive(Clone, Copy)]
struct Life2 {
    /// Selects the descending variant for a single recipient (Angel Whisper).
    whisper: bool,
}

/// Defines the light sprite bank.
const LIGHT: SpriteAssetId = SpriteAssetId(0);

/// Defines the sprite display duration in battle frames.
const SPRITE_TICKS: usize = 17;

/// Defines the light mesh display duration in battle frames.
const MESH_TICKS: usize = 11;

/// Identifies the center frame, which takes the facing of the recipient or of the source.
const FRAME: usize = 0;

/// Identifies the saved center in world axes.
const CENTER: usize = 0;

/// Identifies the saved point that supplies the center's world X/Z.
const HORIZONTAL: usize = 1;

/// Identifies the saved actor placement that supplies the center's world Y.
const HEIGHT: usize = 2;

/// Defines the age that shows the angel.
const ANGEL_AGE: u32 = 29;

/// Defines the angel's visible duration in battle frames: it hides on age 54.
const ANGEL_TICKS: u16 = 25;

/// Defines the age that reveals every result.
const REVEAL_AGE: u32 = 60;

/// Defines the age on which the root flow returns and the arena fade ends.
const RETURN_AGE: u32 = 75;

/// Returns the sprite colors: raw RGB `0x80 - age * 6`, doubled below 128.
const fn sprite_colors() -> [Vec4; SPRITE_TICKS] {
    let mut colors = [Vec4::ONE; SPRITE_TICKS];
    let mut age = 1;
    while age < SPRITE_TICKS {
        let intensity = color::modulation(0x80 - age as i32 * 6);
        colors[age] = Vec4::new(intensity, intensity, intensity, 1.0);
        age += 1;
    }
    colors
}

/// Lists the sprite colors in sprite age order.
static SPRITE_COLORS: [Vec4; SPRITE_TICKS] = sprite_colors();

/// Raises the stage fade by `0x199` per frame for ten frames, holds Q12 `0x1000` and lowers it from age 67 by `0x200` per frame.
const BRIGHTNESS: StageRamp = StageRamp {
    delay: 0,
    rise_step: 0x199 << 16,
    rise_frames: 10,
    hold: 0x1000,
    fall_age: 67,
    fall_from: 0x1000 << 16,
    fall_step: 0x200 << 16,
};

/// Returns the actor fade word write on `age` for recipients or for the other actors.
///
/// Every actor fades as Q12 `age * 0x199` before age 10, then keeps the age-9
/// word `0xe61`. Recipients restart from `0x1000` on age 38 and lose `0xe3`
/// per frame through age 56, then keep `0x1000 - 18 * 0xe3 = 10`. The other
/// actors restart from `0x1000` on age 67 and lose `0x200` per frame. A
/// pulsing status steps the kept words.
fn actor_fade(age: i32, recipients: bool) -> FadeWrite {
    match (age, recipients) {
        (0..10, _) => FadeWrite::Set((age * 0x199) as i16),
        (38..57, true) => FadeWrite::Set((0x1000 - (age - 38) * 0xe3) as i16),
        (67.., false) => FadeWrite::Set((0x1000 - (age - 67) * 0x200) as i16),
        _ => FadeWrite::Hold,
    }
}

/// Builds a light mesh for native radius `radius` and native pitch `pitch`.
///
/// With `q = (r << 12) / 700`, the X/Z scale starts at `q / 2` and grows by
/// `q / 8` per frame. The Y scale starts at `q / 3 * 2` and shrinks by a step
/// that starts at an eighth of it and loses `step >> 4` per frame; it stops at
/// zero. Native pitch `0x800` turns the mesh upside down. The raw control is
/// `0x80` on ages 0 and 1, then `0x80 - (age - 2) * 16`, and multiplies the
/// mesh colors by `2 * control / 255` below `0x80`.
fn light(radius: i32, pitch: i32) -> EffectOperation {
    let q = Q12::ratio(radius, 700).0;
    let growth = q / 8;
    let mut flat = q / 2;
    let mut height = (q / 3) * 2;
    let mut step = height / 8;
    let mut samples = Vec::with_capacity(MESH_TICKS);
    for age in 0..MESH_TICKS as i32 {
        let control = if age < 2 { 0x80 } else { 0x80 - (age - 2) * 16 };
        samples.push(MeshSample {
            transform: Transform {
                translation: Vec3::ZERO,
                rotation: euler_yxz(IVec3::new(pitch, 0, 0)),
                scale: Vec3::new(flat as f32, height as f32, flat as f32) / 4096.0,
            },
            display_mix: color::keep(color::modulation(control)),
            ..MeshSample::IDENTITY
        });
        flat += growth;
        height = (height - step).max(0);
        step -= step >> 4;
    }
    EffectOperation::Mesh(MeshRecipe {
        anchor: EffectAnchor::saved(CENTER),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}

/// Builds a sprite within native radius `radius` of the center.
///
/// A rising sprite starts native `0..=232` above the center with upward speed
/// `100..=219`; a falling sprite starts `100..=332` below it with downward
/// speed `90..=189`. The speed loses `speed >> 4` after each frame. The Q12 scale is
/// `0x555 * (0x800..=0x13ff) >> 12`; the sprite sits `scale >> 3` native units
/// toward the camera.
fn sprite(context: &mut EffectContext, radius: i32, falling: bool) -> EffectOperation {
    let x = context.random.random_range(-radius..radius);
    let lift = context.random.random_range(0..233);
    let z = context.random.random_range(-radius..radius);
    let (y, mut speed) = if falling {
        (lift + 100, context.random.random_range(90..190))
    } else {
        (-lift, context.random.random_range(-219..-99))
    };
    let mut position = IVec3::new(x, y, z);
    let scale = Q12(0x555).mul(context.random.random_range(0..0xc00) + 0x800);
    let mut path = Vec::with_capacity(SPRITE_TICKS);
    for _ in 0..SPRITE_TICKS {
        path.push(world_float(position));
        position.y += speed;
        speed -= speed >> 4;
    }
    let origin = path.first().cloned().unwrap_or(Vec3::ZERO);
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            assets: SpriteChoice::Fixed(LIGHT),
            color: SpriteColor::Steps(&SPRITE_COLORS),
            anchor: EffectAnchor {
                radial: AnchorRadial::Fixed {
                    distance: -((scale >> 3) as f32) * BATTLE_SCALE,
                },
                ..EffectAnchor::saved(CENTER)
            },
            scale: SpriteScale::uniform(Q12(scale).to_f32()),
            ..SpriteRecipe::DEFAULT
        },
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: origin },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        integrator: ParticleIntegrator::Path(path.into()),
        ..ParticleRecipe::DEFAULT
    })
}

impl EffectBehavior for Life2 {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let single = context.recipients == 1;
        let descend = single && self.whisper;
        let (radius, count) = if single { (700, 4) } else { (0x578, 5) };
        let mut operations = Vec::new();
        if age == 0 {
            // One recipient supplies the center's X/Z, height and facing; several
            // recipients supply X/Z and the source supplies height and facing.
            let (horizontal, actor) = if single {
                (
                    EffectAnchor::recipient(PointSelection::Attachment(0)),
                    EffectAnchor::recipient(PointSelection::Placement),
                )
            } else {
                (
                    EffectAnchor::INVOCATION,
                    EffectAnchor::source(PointSelection::Placement),
                )
            };
            operations.push(EffectOperation::CaptureAnchor {
                slot: AnchorSlot(HORIZONTAL),
                anchor: horizontal,
            });
            operations.push(EffectOperation::CaptureAnchor {
                slot: AnchorSlot(HEIGHT),
                anchor: actor.clone(),
            });
            operations.push(EffectOperation::CaptureFrame(FrameRecipe {
                slot: FrameSlot(FRAME),
                origin: EffectAnchor::split(HORIZONTAL, HEIGHT),
                axes: Vec3::ONE,
                heading: FrameHeading::FacingOf(actor),
                // The descending center lies native 0xa00 above the base: native -Y is Bevy +Y.
                offset: if descend {
                    Vec3::new(0.0, 0xa00 as f32 * BATTLE_SCALE, 0.0)
                } else {
                    Vec3::ZERO
                },
                reach: None,
                floor: false,
            }));
            operations.push(EffectOperation::CaptureAnchor {
                slot: AnchorSlot(CENTER),
                anchor: EffectAnchor::frame(FRAME, Vec3::ZERO),
            });
            operations.push(EffectOperation::sound(SoundRecipe::at(
                0x1a7,
                EffectAnchor::saved(CENTER),
            )));
            operations.push(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(BRIGHTNESS.weights(RETURN_AGE)),
                    color: Vec3::ZERO,
                },
                target: ArenaTarget::Mix,
            });
            // Fades mix toward black; their leases end on the return age.
            for (actors, recipients) in
                [(FadeActors::Recipients, true), (FadeActors::Others, false)]
            {
                operations.push(EffectOperation::ActorFade {
                    actors,
                    fade: ActorFadeRecipe {
                        writes: Cow::Owned(
                            (0..RETURN_AGE as i32)
                                .map(|age| actor_fade(age, recipients))
                                .collect(),
                        ),
                        color: Vec3::ZERO,
                    },
                });
            }
            // The fade worker holds every actor's fade fields until the return age.
            operations.push(EffectOperation::LeaseActors {
                kind: ActorLeaseKind::HidePointer,
                lease: ActorLease {
                    selection: StageSelection::Group(ActorGroup::All),
                    coincident: StageCoincident::Exclude,
                    ticks: RETURN_AGE as u16,
                },
            });
        }
        if (12..=30).contains(&age) && age.is_multiple_of(3) {
            operations.push(light(radius, if descend { 0 } else { 0x800 }));
        }
        if (24..=38).contains(&age) {
            for _ in 0..count {
                let operation = sprite(context, radius, descend);
                operations.push(operation);
            }
        }
        if age == ANGEL_AGE {
            // The native Y step is -80 (rise) or 60 (descent); the angel moves by half
            // the step on its first 14 frames and by the step after.
            let (step, drop) = if descend { (60.0, 0x200) } else { (-80.0, 0) };
            let slow = MotionPhase {
                ticks: 14,
                travel: 0.0,
                velocity: velocity_vec(Vec3::new(0.0, step / 2.0, 0.0)),
                acceleration: Vec3::ZERO,
            };
            let fast = MotionPhase {
                ticks: ANGEL_TICKS - 14,
                velocity: velocity_vec(Vec3::new(0.0, step, 0.0)),
                ..slow.clone()
            };
            // The descending angel shows native 0x200 below the center.
            let anchor =
                EffectAnchor::frame(FRAME, Vec3::new(0.0, -(drop as f32) * BATTLE_SCALE, 0.0));
            operations.push(EffectOperation::Model(ModelRecipe {
                asset: ModelAssetId(0),
                slot: ModelSlot(0),
                ticks: ANGEL_TICKS,
                anchor: anchor.clone(),
                motion: Some(MotionPath {
                    target: anchor,
                    offset: Vec3::ZERO,
                    facing: MotionFacing::Fixed,
                    phases: Cow::Owned(vec![slow, fast]),
                }),
                ..ModelRecipe::DEFAULT
            }));
        }
        let mut branch = context.branch(single.then_some(0), 0);
        branch.start_all(operations)?;
        if age == REVEAL_AGE {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age >= RETURN_AGE))
    }
}
