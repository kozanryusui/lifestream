//! Defines JIBASIRI, a ground shock that runs from the acting enemy to each recipient.
//!
//! Grand Spark plays [`JIBASIRI`](crate::enemy::jibasiri::JIBASIRI). [`Jibasiri`] runs a branch for
//! each result recipient, starting four ticks apart. Each branch moves a ground emitter from below
//! the acting enemy toward the recipient in tenths of the distance and lights the screen red.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Saves the source and recipient points and plays sound `0x173` on channel 1. |
//! | 0..=11 | Emitter step `age`: a `GEKI1` ground flash at the old emitter point, then a bouncing `HAHEN1` fragment and a `KEMU1` puff at the moved point. |
//! | 0..=29 | Adds the red screen overlay. |
//! | 8..=14 | Starts a `BAKU1` burst and a `KEMU1` cloud near the recipient: actor-pool children of ages 7..=13, which draw from the next tick. |
//! | 8..=14 | Moves the camera focus up and down by 32 native units. |
//! | 10 | Throws eight `HAHEN1` fragments around the recipient, starts the growing `BAKU11` shock mesh and plays sound `0xfa` on channel 2. |
//! | 12 | Reveals the recipient's result. |
//! | 30 | Ends the branch; the root returns after the last branch ends. |
//!
//! # Emitter
//!
//! The source is the acting enemy's first attachment and the recipient point
//! is the recipient's first attachment. The emitter starts on the ground
//! below the source and moves by `trunc((target - source) / 10)` in native X
//! and Z, so the last steps pass beyond the recipient. The flash of step `k`
//! faces from the ground point below the source to the old emitter point,
//! turned by native Euler `(0x400, -0x400, 0)`, at uniform Q12 scale
//! `0xe00 + 0x180 * k`. Its control `96 - 24 * age` darkens it over four
//! ticks. Step 0 has no direction: the original's direction basis collapses
//! and draws nothing. The puff sits at independent native X/Z offsets in
//! `[-300, 299]` on the ground and plays its eight groups at Q12 `0x2000`.
//!
//! # Fragments
//!
//! A fragment starts with native velocity `(cos a * 100 >> 12, -100 - random
//! % 200, sin a * 100 >> 12)` for a random angle `a`. After each draw it
//! moves, reflects a positive native Y to zero with a negated Y velocity, gains
//! 20 native units of Y velocity and rolls by `0x200`. It draws a fixed group
//! for 15 ticks: Q12 scale `0x1400` for groups 0..=3 and `0x2000` for the
//! others, gray 128 through age 7 and `(15 - age) * 16` after. Emitter
//! fragments use groups `4 + random % 16`; the eight recipient fragments use
//! `random % 20` and start at the ground with native X/Z offsets in
//! `[-200, 199]`.
//!
//! # Recipient sprites and shock
//!
//! The burst and the cloud sit at independent native offsets in
//! `[-600, 599]` and `[-800, 799]` per axis from the recipient point and play
//! their 12 and 8 groups at Q12 `0x2000`. The shock mesh stands on the ground
//! below the recipient for 30 ticks: it turns by native Y `64` per tick, its
//! Q12 axes are `(0x3000, 0x2000, 0x3000) + 0x100 * age` and its control
//! `128 - 4 * age` darkens it.
//!
//! # Overlay and camera
//!
//! The overlay adds red `(I, 0, 0)` to the screen. The branch draws the
//! intensity, then changes it: `+4` on ages 0..=14, unchanged on age 15 and
//! `-4` from age 16, so the drawn values are `4 * age` up to 60 on ages 15
//! and 16, then fall by 4 to 8 on age 29. On ages 7..=13 the camera focus
//! moves by native Y `-32` on odd ages and `+32` on even ages; the change
//! reaches the view on the next frame.
//!
//! # Differences
//!
//! - The original keeps the source point and the overlay intensity in shared
//!   words: a later branch overwrites the source and all branches step the
//!   same intensity, which no cast resets. Lifestream gives each branch its
//!   own source and an intensity that starts at zero (shared-state side effect
//!   between owners and casts).
//! - `KEMU1` has no texture of its own; its records address texture page 58,
//!   which is the stage page `seffect1` (GEKI2 binds `seffect1` for the same
//!   table). The PC version binds no texture to the emitter puff, so it draws
//!   nothing, and binds the stage page `seffect3` to the recipient cloud. The
//!   definition draws both from `seffect1`, as the PlayStation version does
//!   by page.
//! - The game leaves a fragment's roll word uninitialized; the definition
//!   starts it at a random angle. Category: uninitialized values.

use crate::native::{native, world_float, world_vec};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::{angular_rate, spin_rate};
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, QuadSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        CameraOffset, CameraRecipe, EffectAnchor, EffectOperation, FrameHeading, FrameRecipe,
        FrameSlot, MeshAnimation, MeshAssetId, MeshMotion, MeshRecipe, MeshSample,
        ParticleDistribution, ParticleIntegrator, ParticleRecipe, PointSelection, ScreenOrigin,
        SoundRecipe, SoundVoice, SpriteAngle, SpriteAssetId, SpriteChoice, SpriteColor,
        SpritePlayback, SpriteRecipe, SpriteRotation, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::Result;
use bevy::prelude::*;
use lifestream_types::SoundChannel;
use rand::RngExt;
use std::{borrow::Cow, sync::Arc};

const START_SOUND: u16 = 0x173;
const SHOCK_SOUND: u16 = 0xfa;

/// Declares JIBASIRI's meshes, overlay quad, sprite banks and dispatch entry.
///
/// Palette rows are each table's packed palette `>> 6` minus the texture's
/// palette origin 480.
pub(crate) static JIBASIRI: EffectScript = EffectScript {
    name: "jibasiri",
    assets: &[
        // Native descriptor multipliers 25 precede world-unit conversion.
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(
                FLASH.0,
                "ff7/data/battle/special/jibasiri/geki1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(
                SHOCK.0,
                "ff7/data/battle/special/jibasiri/baku11.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Quad(QuadSource::viewport(OVERLAY, EffectBlend::Additive)),
        // Packed palette 0x7888 gives row 2. The effect directory has no
        // `JI01` texture, so it loads from the battle directory.
        sprite(
            BURST,
            "ff7/data/battle/special/jibasiri/baku1.s",
            "ff7/data/battle/ji01.tex",
            12,
            BURST_PALETTE,
        ),
        // Packed palette 0x7a07 gives row 8 of the stage page `seffect1`.
        sprite(
            CLOUD,
            "ff7/data/battle/special/jibasiri/kemu1.s",
            "ff7/data/battle/seffect1.tex",
            8,
            CLOUD_PALETTE,
        ),
        // Packed palette 0x7848 gives row 1. The `JI00` texture loads from the battle directory.
        sprite(
            FRAGMENT,
            "ff7/data/battle/special/jibasiri/hahen1.s",
            "ff7/data/battle/ji00.tex",
            20,
            FRAGMENT_PALETTE,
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
            EffectBlend::Additive,
        )
    })
}

/// Plays recipient-spaced ground shocks, recipient bursts, overlays and result reveals.
#[derive(Clone)]
struct Jibasiri {
    /// Emitter paths of the started branches, keyed by recipient index.
    paths: Vec<(usize, Emitter)>,
}

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: Jibasiri = Jibasiri { paths: Vec::new() };

/// Holds a recipient branch's native points relative to the ground point below the source.
#[derive(Clone)]
struct Emitter {
    /// Native X/Z emitter step per tick: `trunc((target - source) / 10)`; Y is zero.
    step: IVec3,
    /// Native recipient point.
    target: IVec3,
}

/// Identifies the world-aligned frame on the ground below the source.
const GROUND: usize = 0;

/// Identifies the `GEKI1` ground flash mesh.
const FLASH: MeshAssetId = MeshAssetId(0);
/// Identifies the `BAKU11` shock mesh.
const SHOCK: MeshAssetId = MeshAssetId(1);
/// Identifies the red overlay quad.
const OVERLAY: MeshAssetId = MeshAssetId(2);

/// Identifies the `BAKU1` burst bank.
const BURST: SpriteAssetId = SpriteAssetId(0);
/// Identifies the `KEMU1` cloud and puff bank.
const CLOUD: SpriteAssetId = SpriteAssetId(1);
/// Identifies the `HAHEN1` fragment bank.
const FRAGMENT: SpriteAssetId = SpriteAssetId(2);

/// Selects the burst palette row.
const BURST_PALETTE: u8 = 2;
/// Selects the cloud and puff palette row.
const CLOUD_PALETTE: u8 = 8;
/// Selects the fragment palette row.
const FRAGMENT_PALETTE: u8 = 1;

/// Starts [recipient branches](crate#recipient-branches) four ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);

/// Defines the [recipient branch](crate#recipient-branches) length in ticks.
const BRANCH_TICKS: u32 = 30;

/// Defines the number of emitter steps, one per tick from branch age zero.
const STEPS: u32 = 12;

/// Defines the duration of a ground flash in battle frames.
const FLASH_TICKS: u16 = 4;

/// Defines a fragment's draw count.
const FRAGMENT_TICKS: usize = 15;

/// Defines the ground flash's local pose before the heading turn.
///
/// Native Euler `(0x400, -0x400, 0)` converts to Bevy X `+PI/2` and Y `+PI/2`,
/// applied X first: `Ry(PI/2) * Rx(PI/2) = (0.5, 0.5, -0.5, 0.5)`.
const FLASH_POSE: Quat = Quat::from_xyzw(0.5, 0.5, -0.5, 0.5);

impl EffectBehavior for Jibasiri {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            if age == 0 {
                let source = context
                    .source
                    .as_ref()
                    .and_then(|source| source.attachments.first().cloned().flatten());
                let target = context
                    .recipient_points
                    .get(recipient)
                    .and_then(|point| point.as_ref())
                    .map(|point| point.position);
                if let Some((source, target)) = source.zip(target) {
                    // Points relative to the ground point below the source.
                    let ground = native(source).with_y(0);
                    let target = native(target) - ground;
                    let step = IVec3::new(target.x / 10, 0, target.z / 10);
                    self.paths.push((recipient, Emitter { step, target }));
                }
            }
            let Some(emitter) = self
                .paths
                .iter()
                .find(|(owner, _)| *owner == recipient)
                .map(|(_, emitter)| emitter.clone())
            else {
                continue;
            };
            let mut operations = Vec::new();
            if age < STEPS {
                let old = emitter.step * age as i32;
                let moved = emitter.step * (age as i32 + 1);
                if let Some(flash) = flash(age, old) {
                    operations.push(flash);
                }
                let mut path = fragment_path(context);
                path.group = 4 + context.random.random_range(0..16);
                operations.push(path.operation(moved));
                let puff = moved
                    + IVec3::new(
                        context.random.random_range(-300..300),
                        0,
                        context.random.random_range(-300..300),
                    );
                operations.push(sprite_at(CLOUD, puff));
            }
            // The actor-pool children of branch ages 7..=13 draw from the next tick
            // and do not hold the action.
            if (8..15).contains(&age) {
                let burst = emitter.target + spread(context, 600);
                let cloud = emitter.target + spread(context, 800);
                operations.push(EffectOperation::detached(sprite_at(BURST, burst)));
                operations.push(EffectOperation::detached(sprite_at(CLOUD, cloud)));
            }
            if age == 8 {
                operations.push(EffectOperation::Camera(SHAKE));
            }
            if age == 10 {
                for _ in 0..8 {
                    let start = IVec3::new(
                        emitter.target.x + context.random.random_range(-200..200),
                        0,
                        emitter.target.z + context.random.random_range(-200..200),
                    );
                    let mut path = fragment_path(context);
                    path.group = context.random.random_range(0..20);
                    operations.push(path.operation(start));
                }
                operations.push(shock(emitter.target.with_y(0)));
            }
            let mut branch = context.branch(Some(recipient), 0);
            if age == 0 {
                branch.start(EffectOperation::CaptureFrame(FrameRecipe {
                    slot: FrameSlot(GROUND),
                    origin: EffectAnchor::source(PointSelection::Attachment(0))
                        .unshifted()
                        .ground(),
                    axes: Vec3::ONE,
                    heading: FrameHeading::Direction(Vec3::Z),
                    offset: Vec3::ZERO,
                    reach: None,
                    floor: false,
                }))?;
                branch.start(EffectOperation::sound(SoundRecipe::center(START_SOUND)))?;
                branch.start(EffectOperation::Mesh(overlay()))?;
            }
            branch.start_all(operations)?;
            if age == 10 {
                branch.start(EffectOperation::Sound {
                    voice: SoundVoice::Channel(SoundChannel::Channel2),
                    recipe: SoundRecipe::center(SHOCK_SOUND),
                })?;
            }
            if age == 12 {
                branch.start(EffectOperation::RevealRecipient)?;
            }
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)?,
        ))
    }
}

/// Defines the camera focus moves of branch ages 7..=13 in Bevy world units, one per view frame.
///
/// Native focus Y `-32` on odd ages and `+32` on even ages becomes Bevy Y
/// `-y * 0.01`.
const SHAKE: CameraRecipe = CameraRecipe {
    ticks: 7,
    samples: Cow::Borrowed(&[
        focus(0.32),
        focus(-0.32),
        focus(0.32),
        focus(-0.32),
        focus(0.32),
        focus(-0.32),
        focus(0.32),
    ]),
};

/// Returns a camera offset that moves the focus by `y` Bevy world units.
const fn focus(y: f32) -> CameraOffset {
    CameraOffset {
        focus: Vec3::new(0.0, y, 0.0),
        ..CameraOffset::ZERO
    }
}

/// Samples independent native offsets in `[-extent, extent - 1]` per axis.
fn spread(context: &mut EffectContext, extent: i32) -> IVec3 {
    IVec3::new(
        context.random.random_range(-extent..extent),
        context.random.random_range(-extent..extent),
        context.random.random_range(-extent..extent),
    )
}

/// Defines the red overlay of a branch: intensity `I` drawn as additive RGB `(I, 0, 0) / 255`.
fn overlay() -> MeshRecipe {
    let mut intensity = 0_i32;
    let samples: Vec<MeshSample> = (0..BRANCH_TICKS)
        .map(|age| {
            let shown = intensity;
            if age < 16 {
                intensity += 4;
            }
            if age > 14 {
                intensity -= 4;
            }
            MeshSample {
                display_mix: Vec4::new(color::flat(shown), 0.0, 0.0, 1.0),
                ..MeshSample::IDENTITY
            }
        })
        .collect();
    MeshRecipe {
        mesh: OVERLAY,
        motion: Some(MeshMotion::Screen(ScreenOrigin::CENTER)),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Defines the ground flash of emitter step `step` at native offset `old` from the ground point below the source.
///
/// Returns `None` on a zero direction, where the original draws nothing.
fn flash(step: u32, old: IVec3) -> Option<EffectOperation> {
    // The flash faces along the native X/Z direction to the old point; Bevy negates native Z.
    let direction = Vec3::new(old.x as f32, 0.0, -(old.z as f32)).try_normalize()?;
    let heading = Quat::from_rotation_arc(Vec3::NEG_Z, direction);
    // Native uniform Q12 scale 0xe00 + 0x180 * step.
    let scale = Q12((0xe00 + 0x180 * step) as i32).to_f32();
    // Native control `96 - 24 * age` modulates the colors.
    let pose = |control: i32| MeshSample {
        transform: Transform {
            rotation: heading * FLASH_POSE,
            scale: Vec3::splat(scale),
            ..Transform::IDENTITY
        },
        display_mix: color::keep(color::modulation(control)),
        ..MeshSample::IDENTITY
    };
    let samples: Arc<[MeshSample]> = (0..FLASH_TICKS)
        .map(|age| pose(96 - 24 * i32::from(age)))
        .collect();
    Some(EffectOperation::Mesh(MeshRecipe {
        anchor: EffectAnchor::frame(GROUND, world_float(old)).unshifted(),
        mesh: FLASH,
        animation: MeshAnimation::Samples(samples),
        ..MeshRecipe::DEFAULT
    }))
}

/// Defines the shock mesh on the ground at native offset `point` from the ground point below the source.
fn shock(point: IVec3) -> EffectOperation {
    // Native X/Z scale 0x3000 + 0x100 * age, Y scale 0x2000 + 0x100 * age and
    // control 128 - 4 * age, ending at age 29.
    let pose = |age: f32| MeshSample {
        transform: Transform {
            scale: Vec3::new(3.0, 2.0, 3.0) + Vec3::splat(age * Q12(256).to_f32()),
            ..Transform::IDENTITY
        },
        display_mix: color::keep(color::modulation(128 - 4 * age as i32)),
        ..MeshSample::IDENTITY
    };
    EffectOperation::Mesh(MeshRecipe {
        anchor: EffectAnchor::frame(GROUND, world_float(point)).unshifted(),
        // Native Y turns by 64 per tick.
        spin: spin_rate(IVec3::new(0, 64, 0)),
        mesh: SHOCK,
        animation: MeshAnimation::Tween {
            ticks: 30,
            from: pose(0.0),
            to: pose(29.0),
            color_delay: 0,
        },
        ..MeshRecipe::DEFAULT
    })
}

/// Defines a camera-facing sprite of `asset` playing its groups at native offset `point` from the ground point below the source.
fn sprite_at(asset: SpriteAssetId, point: IVec3) -> EffectOperation {
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::frame(GROUND, world_float(point)).unshifted(),
            // Native Q12 scale 0x2000 is 2.0.
            scale: SpriteScale::uniform(2.0),
            palettes: SpriteChoice::Fixed(if asset == BURST {
                BURST_PALETTE
            } else {
                CLOUD_PALETTE
            }),
            assets: SpriteChoice::Fixed(asset),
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

/// Holds a bouncing fragment's native path and its fixed group.
struct FragmentPath {
    /// Native offsets from the birth point, one per draw.
    points: Vec<Vec3>,
    /// Fixed sprite group in `0..20`.
    group: usize,
}

/// Samples a fragment's launch and integrates its native path.
fn fragment_path(context: &mut EffectContext) -> FragmentPath {
    let angle = context.random.random_range(0..4096) as f32 * Angle::RADIANS_PER_UNIT;
    // Q12 products shift right by 12, which rounds toward negative infinity.
    let mut velocity = Vec3::new(
        (angle.cos() * 100.0).floor(),
        -100.0 - context.random.random_range(0..200) as f32,
        (angle.sin() * 100.0).floor(),
    );
    let mut position = Vec3::ZERO;
    let mut points = Vec::with_capacity(FRAGMENT_TICKS);
    for _ in 0..FRAGMENT_TICKS {
        points.push(position);
        position += velocity;
        if position.y > 0.0 {
            position.y = 0.0;
            velocity.y = -velocity.y;
        }
        velocity.y += 20.0;
    }
    FragmentPath { points, group: 0 }
}

impl FragmentPath {
    /// Builds the fragment at native offset `start` from the ground point below the source.
    fn operation(&self, start: IVec3) -> EffectOperation {
        let path: Arc<[Vec3]> = self.points.iter().map(|point| world_vec(*point)).collect();
        // Native Q12 scale 0x1400 for groups 0..=3 and 0x2000 for the others.
        let scale = if self.group < 4 { 1.25 } else { 2.0 };
        EffectOperation::ParticleBurst(ParticleRecipe {
            sprite: SpriteRecipe {
                anchor: EffectAnchor::frame(GROUND, world_float(start)).unshifted(),
                playback: SpritePlayback::Hold {
                    frame: SpriteChoice::Fixed(self.group),
                    ticks: FRAGMENT_TICKS as u16,
                },
                scale: SpriteScale::uniform(scale),
                rotation: SpriteRotation {
                    phase: SpriteAngle::Random,
                    // Native view Y reverses, so roll +0x200 per tick turns negative.
                    speed: -angular_rate(0x200 as f32),
                },
                // Native RGB 128 through age 7, then (15 - age) * 16 to 16 at age 14.
                color: SpriteColor::Fade {
                    from: Vec4::ONE,
                    to: Vec3::splat(color::modulation(16)).extend(1.0),
                    start: 7,
                    end: 14,
                },
                assets: SpriteChoice::Fixed(FRAGMENT),
                palettes: SpriteChoice::Fixed(FRAGMENT_PALETTE),
                ..SpriteRecipe::DEFAULT
            },
            count: 1,
            distribution: ParticleDistribution::Independent {
                position: VectorSpread::Fixed { value: Vec3::ZERO },
                velocity: VectorSpread::Fixed { value: Vec3::ZERO },
            },
            integrator: ParticleIntegrator::Path(path),
            ..ParticleRecipe::DEFAULT
        })
    }
}
